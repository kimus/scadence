#!/usr/bin/env python3
"""macOS solid-face Extrude regression; run from the repo root after building Scadence."""

import json
import math
from pathlib import Path
import subprocess
import tempfile

from edge_checks import orthographic_fixture


def event(t, kind, **values):
    return dict(t=t, type=kind, **values)


def tap(t, key):
    return event(t, "tap", key=key)


def click(t, point):
    return event(t, "tap", x=point[0], y=point[1])


def menu(t, key):
    return dict(t=t, menu=key)


def run(tmp, name, sequence, seconds, snap=None):
    script = tmp / f"{name}.json"
    tree = tmp / f"{name}.tree"
    script.write_text(json.dumps(orthographic_fixture(sequence)))
    args = ["target/debug/scadence", "--script", str(script), "--realtime", "--frames",
            str(int(seconds * 60)), "--tree", str(tree)]
    if snap:
        args += ["--snap", snap]
    result = subprocess.run(args, capture_output=True, timeout=24)
    assert result.returncode == 0, result.stderr.decode()
    return json.loads(tree.read_text())["elements"]


def element(elements, key):
    return next(e for e in elements if e.get("key") == key)


def absent(elements, key):
    return all(e.get("key") != key for e in elements)


def text(elements, value):
    return any(value in (e.get("text") or "") for e in elements)


def enter_value(t, value):
    return [dict(t=t, focus_key="input"), event(t + .10, "key", name="a", cmd=True),
            event(t + .18, "paste", text=value), event(t + .32, "key", name="Enter")]


def project(rect, point):
    left, top, w, h = rect
    x, y, z = [a - b for a, b in zip(point, [10, 5, 2.5])]
    sy, cy = math.sin(-.5), math.cos(-.5)
    sp, cp = math.sin(-.65), math.cos(-.65)
    scale = .42 * min(w, h) / math.hypot(10, 5, 2.5)
    u = (cy*x - sy*y)*scale
    v = (cp*z - sp*(sy*x + cy*y))*scale
    return left + w/2 + u, top + h/2 - v


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "plate.scadence"
    source = ('// scadence-model:1\nconst width = 20;\n'
              'const plate = box({ size: [width, 10, 5] });\n\n'
              'view({ items: { plate: { name: "Plate" } } });\n')
    model.write_text(source)
    start = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "open", start, 1.15)
    rect = element(opened, "preview-surface")["rect"]
    right = project(rect, [20, 5, 2.5])
    top = project(rect, [10, 5, 5])
    pick = start + [click(.90, right)]
    draft_steps = pick + [tap(1.16, "model-extrude")]
    draft = run(tmp, "draft", draft_steps + [menu(1.9, "file-save")], 2.35,
                "target/solid-face-extrude.png")
    arrow = element(draft, "model-extrude-arrow")["rect"]
    assert arrow[0] + arrow[2]/2 > right[0] and arrow[1] + arrow[3]/2 > right[1]
    assert element(draft, "model-extrude-mode-add")["label"] == "Add to Body"
    assert element(draft, "model-extrude-mode-new")["label"] == "New Body"
    assert absent(draft, "model-extrude-status")
    assert absent(draft, "model-item-body") and model.read_text() == source

    cancelled = run(tmp, "cancel", draft_steps + [tap(1.55, "model-extrude-mode-new"),
                    event(1.79, "key", name="Escape"), menu(2.15, "file-save")], 2.65)
    assert absent(cancelled, "model-extrude-distance") and absent(cancelled, "model-item-body")
    assert model.read_text() == source

    added = run(tmp, "add", draft_steps + enter_value(1.6, "4") + [menu(2.45, "file-save")], 2.95)
    added_source = model.read_text()
    assert 'const body_1 = extrude(plate.face("right"), { distance: 4 });' in added_source
    assert added_source.index("const body_1") < added_source.index("view(")
    assert element(added, "model-item-plate")["label"] == "Plate"
    assert absent(added, "model-item-body") and text(added, "Face · right") and text(added, "Add to Body")

    resized = added_source.replace("width = 20", "width = 24")
    edit = [tap(.9, "model-code"), dict(t=1.17, focus_key="source-editor"),
            event(1.30, "key", name="a", cmd=True), event(1.44, "paste", text=resized),
            tap(1.96, "model-item-eye-plate"), menu(2.25, "file-save")]
    run(tmp, "resize-hide", start + edit, 2.8)
    reopened = run(tmp, "reopen", start, 1.6)
    assert 'const width = 24' in model.read_text() and 'plate: { name: "Plate", visible: false }' in model.read_text()
    assert element(reopened, "model-item-eye-plate")["label"] == "Show Plate" and absent(reopened, "model-item-body")

    model.write_text(source)
    separate = run(tmp, "new", draft_steps + [tap(1.55, "model-extrude-mode-new")]
                   + enter_value(1.8, "4") + [menu(2.65, "file-save")], 3.1)
    saved = model.read_text()
    assert 'const body_1 = extrude(plate.face("right"), { distance: 4, result: { mode: "new" } });' in saved
    assert element(separate, "model-item-plate")["label"] == "Plate"
    assert element(separate, "model-item-body")["label"] == "Body 02"

    model.write_text(source)
    mixed = run(tmp, "mixed", pick + [dict(t=1.2, hold="shift"), click(1.32, top), dict(t=1.5, hold="")], 1.9)
    assert element(mixed, "model-solid-selection")["text"] == "2 faces"
    assert absent(mixed, "model-extrude")

    unsupported = source.replace("const plate = box({ size: [width, 10, 5] });",
                                  "const outline = rectangle({ at: [0,0], size: [width,10] });\n"
                                  "const plate = extrude(outline, { distance: 5 });")
    model.write_text(unsupported)
    other = run(tmp, "unsupported", start + [click(.90, right)], 1.55)
    assert element(other, "model-solid-selection")["text"] == "1 face"
    assert absent(other, "model-extrude") and text(other, "Extrude supports full box faces")

print("Solid-face Extrude: side-face preview, cancel, Add to Body, New Body, resize/reopen, and selection guards")
