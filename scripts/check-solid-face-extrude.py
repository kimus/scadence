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
    assert arrow[2:] == [36., 36.]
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
    arrow_center = [arrow[0] + arrow[2] / 2, arrow[1] + arrow[3] / 2]
    one_mm = project(rect, [21, 5, 2.5])
    push = event(1.63, "drag", x=arrow_center[0], y=arrow_center[1],
                 dx=-14 * (one_mm[0] - right[0]), dy=-14 * (one_mm[1] - right[1]), dur=.28)
    pushed = run(tmp, "pushed-preview", draft_steps + [push], 2.24, "target/solid-face-push.png")
    assert any(e.get("key") == "input" and e.get("text") == "-4" for e in pushed)
    assert absent(pushed, "model-extrude-mode-new") and model.read_text() == source
    pushed = run(tmp, "pushed-commit", draft_steps + [push, event(2.18, "key", name="Enter"),
                 menu(2.66, "file-save")], 3.15)
    assert 'extrude(plate.face("right"), { distance: -4 });' in model.read_text()
    assert element(pushed, "model-item-plate")["label"] == "Plate" and absent(pushed, "model-item-body")

    model.write_text(source)
    collapse = run(tmp, "reject-collapse", draft_steps + enter_value(1.6, "-20") +
                   [menu(2.45, "file-save")], 2.95)
    assert element(collapse, "model-extrude-status")["text"] == "Push must leave some thickness"
    assert model.read_text() == source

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

    rectangular = source.replace("const plate = box({ size: [width, 10, 5] });",
                                 "const outline = rectangle({ at: [0,0], size: [width,10] });\n"
                                 "const plate = extrude(outline, { distance: 5 });")
    model.write_text(rectangular)
    side = start + [click(.90, right), tap(1.16, "model-extrude")]
    side_draft = run(tmp, "rectangular-side-preview", side, 1.65)
    assert element(side_draft, "model-extrude-arrow") and absent(side_draft, "model-extrude-face-hint")
    run(tmp, "rectangular-side-commit", side + enter_value(1.65, "6") + [menu(2.36, "file-save")], 2.85)
    assert 'const body_1 = extrude(plate.face("right"), { distance: 6 });' in model.read_text()

    unsupported = rectangular.replace("size: [width,10]", "size: [width,10], cornerRadius: 2")
    model.write_text(unsupported)
    other = run(tmp, "unsupported", start + [click(.90, right)], 1.55)
    assert element(other, "model-solid-selection")["text"] == "1 face"
    assert element(other, "model-extrude") and absent(other, "model-extrude-face-hint")
    denied = run(tmp, "unsupported-hint", start + [click(.90, right), tap(1.16, "model-extrude")], 1.65)
    assert "can’t be extruded" in element(denied, "model-extrude-face-hint")["text"]
    assert absent(denied, "model-extrude-distance") and model.read_text() == unsupported

    cap = start + [click(.90, top), tap(1.16, "model-extrude")]
    draft_cap = run(tmp, "cap-preview", cap, 1.75, "target/sketch-extrude-cap.png")
    assert element(draft_cap, "model-extrude-arrow") and absent(draft_cap, "model-extrude-face-hint")
    run(tmp, "cap-add", cap + enter_value(1.65, "6") + [menu(2.36, "file-save")], 2.85)
    assert 'const body_1 = extrude(plate.face("top"), { distance: 6 });' in model.read_text()

    model.write_text(unsupported)
    separate_cap = run(tmp, "cap-new", cap + [tap(1.55, "model-extrude-mode-new")]
                       + enter_value(1.8, "4") + [menu(2.65, "file-save")], 3.1)
    assert 'extrude(plate.face("top"), { distance: 4, result: { mode: "new" } });' in model.read_text()
    assert element(separate_cap, "model-item-plate") and element(separate_cap, "model-item-body")

print("Solid-face Extrude: box faces, sketch caps, Add to Body, New Body, resize/reopen, and unsupported-face feedback")
