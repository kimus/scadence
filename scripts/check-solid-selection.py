#!/usr/bin/env python3
"""macOS solid-picking checks; run after cargo build -p scadence."""

import json
import math
from pathlib import Path
import subprocess
import tempfile

from edge_checks import orthographic_fixture


def event(t, kind, **values):
    return dict(t=t, type=kind, **values)


def keytap(t, key):
    return event(t, "tap", key=key)


def pointer(t, kind, point):
    x, y = point
    return event(t, kind, x=x, y=y)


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


def item(elements, key):
    return next(e for e in elements if e.get("key") == key)


def absent(elements, key):
    return all(e.get("key") != key for e in elements)


def selected(elements, key):
    parent = item(elements, key)["path"].rsplit("/", 1)[0]
    return next(e for e in elements if e["path"] == parent).get("fill") != "#00000000"


def project(rect, point):
    x, y, w, h = rect
    a, b, z = [p - c for p, c in zip(point, [-2.5, 1, 8])]
    sy, cy = math.sin(-.5), math.cos(-.5)
    sp, cp = math.sin(-.65), math.cos(-.65)
    scale = .42 * min(w, h) / math.hypot(35.5, 8, 8)
    return [x + w / 2 + (cy*a - sy*b)*scale, y + h / 2 - (cp*z - sp*(sy*a + cy*b))*scale]


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "selection.scadence"
    source = ('// scadence-model:1\nconst body_1 = box({ at: [-38, -7, 0], size: [23, 16, 16] });\n'
              'const other = box({ at: [10, -7, 0], size: [23, 16, 16] });\n')
    model.write_text(source)
    start = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(model))]
    opened = run(tmp, "open", start, 1.15)
    rect = item(opened, "preview-surface")["rect"]
    a = project(rect, [-26.5, 1, 16])
    b = project(rect, [21.5, 1, 16])
    a_front = project(rect, [-26.5, -7, 8])
    hover = run(tmp, "hover", start + [pointer(.85, "move", a)], 1.35,
                "target/solid-selection-hover.png")
    assert absent(hover, "model-solid-selection")
    dx, dy = 115, -135
    pan = event(.82, "drag", x=a[0], y=a[1], dx=dx, dy=dy, dur=.28, button="secondary")
    unselected = run(tmp, "pan-does-not-select", start + [pan], 1.45)
    assert absent(unselected, "model-solid-selection")
    shifted = (a[0]+dx, a[1]+dy)
    panned = run(tmp, "pan-and-pick", start + [pan, pointer(1.40, "tap", shifted),
                 pointer(1.56, "tap", shifted)], 2.0)
    assert selected(panned, "model-item-body") and not selected(panned, "model-item-other")
    assert model.read_text() == source
    single = run(tmp, "face", start + [pointer(.85, "tap", a), pointer(1.05, "move", a_front)], 1.55)
    badge = item(single, "model-solid-selection")
    assert badge["text"] == "1 face"
    x, y, w, h = item(single, "preview-surface")["rect"]
    bx, by, bw, bh = badge["rect"]
    assert abs(bx + bw/2 - x - w/2) < 1 and 0 < y+h-by-bh < 28
    assert selected(single, "model-item-body") and absent(single, "model-split")

    mixed = start + [pointer(.85, "tap", a), dict(t=1.2, hold="shift"),
                     pointer(1.31, "tap", b), pointer(1.47, "tap", b), dict(t=1.62, hold="")]
    both = run(tmp, "mixed", mixed + [pointer(1.9, "move", a_front), dict(t=2.1, menu="file-save")],
               2.45, "target/solid-selection.png")
    assert item(both, "model-solid-selection")["text"] == "1 face · 1 body"
    assert selected(both, "model-item-body") and selected(both, "model-item-other")
    assert absent(both, "model-split") and absent(both, "history-body-body_1")
    assert model.read_text() == source

    promoted = run(tmp, "promote", mixed + [dict(t=1.91, hold="shift"), pointer(2.03, "tap", a),
                   pointer(2.19, "tap", a), dict(t=2.35, hold=""), pointer(2.52, "move", a_front)], 2.85)
    assert item(promoted, "model-solid-selection")["text"] == "2 bodies"
    assert selected(promoted, "model-item-body") and selected(promoted, "model-item-other")
    toggled = run(tmp, "items-toggle", mixed + [dict(t=1.91, hold="shift"), keytap(2.03, "model-item-other"),
                  dict(t=2.2, hold=""), pointer(2.32, "move", a_front)], 2.72)
    assert item(toggled, "model-solid-selection")["text"] == "1 face"
    assert selected(toggled, "model-item-body") and not selected(toggled, "model-item-other")
    face_off = run(tmp, "toggle-face", mixed + [dict(t=1.91, hold="shift"), pointer(2.03, "tap", a),
                   dict(t=2.2, hold="")], 2.55)
    assert item(face_off, "model-solid-selection")["text"] == "1 body"
    assert not selected(face_off, "model-item-body") and selected(face_off, "model-item-other")

    rebuilt = run(tmp, "rebuild", mixed + [keytap(1.95, "model-code"), dict(t=2.16, focus_key="source-editor"),
                  event(2.3, "key", name="a", cmd=True), event(2.46, "paste", text=source.replace("size: [23,", "size: [24,"))], 3.2)
    assert item(rebuilt, "model-solid-selection")["text"] == "1 body"
    assert selected(rebuilt, "model-item-other") and not selected(rebuilt, "model-item-body")
    empty = rect[0]+rect[2]-70, rect[1]+rect[3]-60
    cleared = run(tmp, "clear", mixed + [pointer(2.0, "tap", empty)], 2.45)
    assert absent(cleared, "model-solid-selection")

    # In a top view the two boxes have identical projected footprints.
    model.write_text('// scadence-model:1\nconst body_1 = box({ at: [-10, -10, 0], size: [20, 20, 8] });\n'
                     'const other = box({ at: [-10, -10, 12], size: [20, 20, 8] });\n')
    p = rect[0]+rect[2]/2, rect[1]+rect[3]/2
    top = start + [event(.85, "drag", x=p[0]+130, y=p[1]+100, dx=0, dy=-105, dur=.24)]
    near = run(tmp, "occlusion", top + [pointer(1.41, "tap", p), pointer(1.56, "tap", p)], 1.95)
    assert selected(near, "model-item-other") and not selected(near, "model-item-body")
    far = run(tmp, "hidden-does-not-occlude", top + [keytap(1.39, "model-item-eye-other"),
              pointer(1.9, "tap", p), pointer(2.05, "tap", p)], 2.42)
    assert selected(far, "model-item-body") and not selected(far, "model-item-other")

print("Solid selection: hover, planar faces, mixed Shift gestures, Items, occlusion, and hidden bodies")
