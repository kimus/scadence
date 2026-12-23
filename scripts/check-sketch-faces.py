#!/usr/bin/env python3
"""macOS viewport regression; run from the repo root after cargo build -p scadence."""

import json
import math
from pathlib import Path
import re
import subprocess
import tempfile

from edge_checks import orthographic_fixture


def event(t, kind, **kwargs):
    return dict(t=t, type=kind, **kwargs)


def tap(t, key):
    return event(t, "tap", key=key)


def menu(t, key):
    return dict(t=t, menu=key)


def replace(t, value):
    return [dict(t=t, focus_key="source-editor"), event(t + .09, "key", name="a", cmd=True),
            event(t + .16, "paste", text=value)]


def run(tmp, name, sequence, seconds):
    script = tmp / f"{name}.json"
    tree = tmp / f"{name}.tree"
    script.write_text(json.dumps(orthographic_fixture(sequence)))
    result = subprocess.run(["target/debug/scadence", "--script", str(script), "--realtime", "--frames",
                             str(int(seconds * 60)), "--tree", str(tree)], capture_output=True, timeout=24)
    assert result.returncode == 0, result.stderr.decode()
    return json.loads(tree.read_text())["elements"]


def key(elements, value):
    return next(e for e in elements if e.get("key") == value)


def text(elements, value):
    return any(value in (e.get("text") or "") for e in elements)


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "slot.scadence"
    model.write_text("// scadence-model:1\nconst width = 5;\n"
                     "const layout = sketch({ drawings: { opening: slot({ at: [0,0], "
                     "width: width, length: 15, angle: 90 }) } });\n")
    start = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(model))]
    probe = run(tmp, "layout", start, 1.15)
    x, y, w, h = key(probe, "preview-surface")["rect"]
    cx, cy = x + w / 2, y + h / 2
    whole = [tap(.85, "model-pick-faces"), event(1.08, "tap", x=cx, y=cy), tap(1.32, "model-commit-faces"),
             event(1.68, "key", name="Enter")]
    divider = [tap(1.96, "model-item-sketch"), tap(2.14, "model-sketch"),
               tap(2.32, "model-sketch-line"), event(2.49, "tap", x=cx - 42, y=cy - 14),
               event(2.70, "tap", x=cx + 42, y=cy + 14), tap(2.95, "sketch-exit")]
    half = [tap(3.16, "model-pick-faces"), event(3.39, "tap", x=cx + 12, y=cy - 12), tap(3.63, "model-commit-faces"),
            event(4.03, "key", name="Enter")]
    created = run(tmp, "create", start + whole + divider + half + [menu(4.7, "file-save")], 5.3)
    original = model.read_text()
    assert original.count("extrude(layout.face(") == 2 and "line_1: line(" in original
    assert "line_1.line" not in original.split("const body_2", 1)[0]
    assert "line_1.line" in original.split("const body_2", 1)[1]
    assert key(created, "model-item-body_2")

    resized = original.replace("width = 5", "width = 6")
    edited = run(tmp, "resize", start + [tap(.8, "model-code")] + replace(1.02, resized)
                 + [menu(1.7, "file-save"), tap(2.0, "model-history-toggle")], 2.6)
    assert model.read_text() == resized
    assert "⚠" not in key(edited, "history-body-body_2")["label"]
    assert "⚠" not in key(edited, "history-extrusion")["label"]

    broken = re.sub(r", line_1: line\(\{ from: \[[^]]+\], to: \[[^]]+\] \}\)", "", resized)
    broken += '\nconst repeated=pattern(body_2,{type:"linear",x:{count:2,spacing:20}});\n'
    assert "line_1: line(" not in broken
    invalid = run(tmp, "remove-divider", start + [tap(.8, "model-code")] + replace(1.02, broken)
                  + [menu(1.7, "file-save"), tap(2, "model-history-toggle")], 2.65)
    assert model.read_text() == broken
    assert key(invalid, "model-item-sketch") and key(invalid, "model-item-body")
    assert "⚠" not in key(invalid, "history-extrusion")["label"]
    assert text(invalid, "Selected face no longer matches") and text(invalid, "Blocked by an earlier feature")

    # Reopening fits the surviving whole body (6 × 15 × 10), not its sketch at z=0.
    fitted_sketch_y = cy + .42 * min(w, h) * math.cos(.65) * 5 / math.sqrt(3**2 + 7.5**2 + 5**2)
    repaired = run(tmp, "reselect", start + [tap(.85, "model-history-toggle"), tap(1.15, "model-reselect-body_2"),
                   event(1.47, "tap", x=cx, y=fitted_sketch_y), tap(1.75, "model-commit-faces"), menu(2.35, "file-save")], 2.9)
    fixed = model.read_text()
    assert "line_1.line" not in fixed and fixed.count("extrude(layout.face(") == 2
    assert not text(repaired, "Selected face no longer matches")
    model.write_text(broken)
    undone = run(tmp, "undo-reselection", start + [tap(.85, "model-history-toggle"), tap(1.15, "model-reselect-body_2"),
                 event(1.47, "tap", x=cx, y=fitted_sketch_y), tap(1.75, "model-commit-faces"), tap(2.25, "model-code"),
                 dict(t=2.48, focus_key="source-editor"), event(2.66, "key", name="z", cmd=True),
                 menu(3.21, "file-save")], 3.75)
    assert model.read_text() == broken and text(undone, "Selected face no longer matches")
        # Closed regions are also directly pickable in the normal viewport.
    regions = tmp / "regions.scadence"
    regions_source = (
        "// scadence-model:1\nconst layout = sketch({ drawings: { "
        "left: rectangle({ at: [-18,-8], size: [14,16] }), "
        "right: rectangle({ at: [4,-8], size: [14,16] }) } });\n"
    )
    regions.write_text(regions_source)
    open_regions = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(regions))]
    left, right = (cx - 57, cy - 19), (cx + 57, cy + 19)
    picked = [event(.85, "tap", x=left[0], y=left[1]), dict(t=1.19, hold="shift"),
              event(1.30, "tap", x=right[0], y=right[1]), dict(t=1.47, hold="")]
    both = run(tmp, "direct-region-picks", open_regions + picked + [menu(1.72, "file-save")], 2.25)
    assert key(both, "model-solid-selection")["text"] == "2 sketch regions"
    assert key(both, "model-extrude") and regions.read_text() == regions_source
    run(tmp, "extrude-direct-picks", open_regions + picked + [tap(1.8, "model-extrude"),
        event(2.22, "key", name="Enter"), menu(2.68, "file-save")], 3.2)
    generated = regions.read_text().split("extrude(layout.face", 1)[1]
    assert '"left.' in generated and '"right.' in generated

    regions.write_text(regions_source + "const cover = box({ at: [-18, -8, 2], size: [14,16,6] });\n")
    covered = run(tmp, "no-pick-through-solid", open_regions + [event(.83, "drag", x=cx+130, y=cy+100,
                  dx=0, dy=-105, dur=.24), event(1.4, "tap", x=cx, y=cy)], 1.95)
    assert key(covered, "model-solid-selection")["text"] == "1 face"

print("Sketch faces: direct region picking, divider, resize, reopen, blocked dependency, reselection, and Undo")