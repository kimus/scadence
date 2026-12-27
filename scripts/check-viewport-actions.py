#!/usr/bin/env python3
"""macOS action rail and draft regression; run from the repo root after building Scadence."""

import json
import math
from pathlib import Path
import re
import subprocess
import tempfile

from edge_checks import orthographic_fixture


def event(t, kind, **values):
    return dict(t=t, type=kind, **values)


def tap(t, key):
    return event(t, "tap", key=key)


def menu(t, key):
    return dict(t=t, menu=key)


def run(tmp, name, sequence, seconds):
    script = tmp / f"{name}.json"
    tree = tmp / f"{name}.tree"
    script.write_text(json.dumps(orthographic_fixture(sequence)))
    result = subprocess.run(["target/debug/scadence", "--script", str(script), "--realtime", "--frames",
                             str(int(seconds * 60)), "--tree", str(tree)], capture_output=True, timeout=24)
    assert result.returncode == 0, result.stderr.decode()
    return json.loads(tree.read_text())["elements"]


def element(elements, key):
    return next(e for e in elements if e.get("key") == key)


def absent(elements, key):
    return all(e.get("key") != key for e in elements)


def center(rect):
    x, y, w, h = rect
    return x + w / 2, y + h / 2


def distance(elements):
    return float(next(e for e in elements if e.get("label") == "Extrusion distance in millimeters")["text"])


def enter_value(t, value):
    return [dict(t=t, focus_key="input"), event(t + .10, "key", name="a", cmd=True),
            event(t + .18, "paste", text=value), event(t + .32, "key", name="Enter")]


def project(rect, point, yaw, pitch):
    x, y, z = point
    _, _, w, h = rect
    cx, cy = center(rect)
    scale = .42 * min(w, h) / 50
    u = (math.cos(yaw) * x - math.sin(yaw) * y) * scale
    v = (math.cos(pitch) * z - math.sin(pitch) * (math.sin(yaw) * x + math.cos(yaw) * y)) * scale
    return cx + u, cy - v


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    model = tmp / "panel.scadence"
    source = ("// scadence-model:1\nconst layout = sketch({ drawings: { outline: "
              "rectangle({ at: [-20,-15], size: [40,30] }) } });\n"
              '\nview({\n    items: {\n        layout: { name: "Panel outline" }\n    }\n});\n')
    model.write_text(source)
    start = [menu(.15, "file-open"), event(.35, "file-dialog", path=str(model))]
    plain = run(tmp, "open", start, 1.15)
    rect = element(plain, "preview-surface")["rect"]
    cx, cy = center(rect)
    assert element(plain, "model-sketch") and absent(plain, "model-split")
    code_button = element(plain, "model-code")["rect"]
    assert absent(plain, "model-pick-faces")
    for name in ["model-extrude", "model-sketch", "model-solids"]:
        icon = element(plain, name)["rect"]
        label = element(plain, name + "-label")
        assert icon[2:] == code_button[2:]
        assert label["text"] and label["rect"][0] > icon[0] + icon[2]
        assert abs(center(label["rect"])[1] - center(icon)[1]) < 1

    orbit = event(.75, "drag", x=cx + 100, y=cy + 90, dx=30, dy=-18, dur=.25)
    selection = start + [orbit, event(1.39, "tap", x=cx, y=cy)]
    picked = run(tmp, "picked", selection, 1.6)
    assert element(picked, "model-solid-selection")["text"] == "1 sketch region"
    assert element(picked, "model-extrude-arrow") and absent(picked, "model-extrude-distance")
    ax, ay = center(element(picked, "model-extrude-arrow")["rect"])
    sideways = event(1.65, "drag", x=ax, y=ay, dx=25, dy=0, dur=.27)
    zero = run(tmp, "start-drag-at-zero", selection + [sideways], 2.45)
    assert distance(zero) == 0 and absent(zero, "model-item-body")
    draft_steps = selection + [tap(1.65, "model-extrude")]
    draft = run(tmp, "draft", draft_steps + [menu(2.35, "file-save")], 2.85)
    arrow = center(element(draft, "model-extrude-arrow")["rect"])
    expected_tip = project(rect, [0, 0, 10], -.2, -.83)
    assert math.dist(arrow, expected_tip) < 1  # The arrow still uses the oblique camera.
    assert distance(draft) == 10
    assert absent(draft, "model-extrude-status")
    assert absent(draft, "model-apply-extrude") and absent(draft, "model-cancel-extrude")
    assert not any("Tab to apply" in (e.get("text") or "") for e in draft)
    assert absent(draft, "model-item-body") and model.read_text() == source
    stepped = run(tmp, "step-distance", draft_steps + [tap(2.15, "model-extrude-distance-up")], 2.65)
    assert distance(stepped) == 12 and absent(stepped, "model-item-body")
    assert model.read_text() == source
    restored_step = run(tmp, "step-back", draft_steps + [tap(2.15, "model-extrude-distance-up"),
                        tap(2.41, "model-extrude-distance-down")], 2.84)
    assert distance(restored_step) == 10 and absent(restored_step, "model-item-body")

    typing = draft_steps + [dict(t=2.1, focus_key="input"), event(2.2, "key", name="a", cmd=True),
                            event(2.3, "paste", text="18")]
    focused = run(tmp, "focused-distance", typing, 2.85)
    assert distance(focused) == 18 and absent(focused, "model-extrude-status")
    assert math.dist(center(element(focused, "model-extrude-arrow")["rect"]),
                     project(rect, [0, 0, 18], -.2, -.83)) < 1

    blurred = run(tmp, "blurred-distance", typing + [dict(t=2.6, focus_key="preview-surface")], 3.2)
    blurred_tip = center(element(blurred, "model-extrude-arrow")["rect"])
    assert math.dist(blurred_tip, project(rect, [0, 0, 18], -.2, -.83)) < 1
    assert absent(blurred, "model-extrude-status") and model.read_text() == source

    drag = event(2.2, "drag", x=arrow[0], y=arrow[1], dx=0, dy=-42, dur=.27)
    dragged = run(tmp, "drag", draft_steps + [drag], 2.95)
    assert distance(dragged) > 18 and distance(dragged) % 2 == 0 and model.read_text() == source
    committed = run(tmp, "commit", draft_steps + [drag] + enter_value(2.8, "16.5")
                    + [menu(3.55, "file-save")], 4.1)
    saved = model.read_text()
    assert saved.count("extrude(layout.face(") == 1 and "distance: 16.5" in saved
    assert "result:" not in saved and saved.index("const body_1 = extrude") < saved.index("view(")
    assert element(committed, "history-extrusion")["label"].startswith("Extrude ·")
    assert absent(committed, "history-distance") and absent(committed, "model-extrude-arrow")
    reopened = run(tmp, "reopen", start + [tap(.9, "model-item-body")], 1.6)
    assert element(reopened, "model-split") and absent(reopened, "model-pick-faces")

    model.write_text(source)
    rejected = run(tmp, "reject-distance", draft_steps + enter_value(2.15, "-2"), 2.8)
    assert element(rejected, "model-extrude-status")["text"] == "Enter a positive distance"
    assert absent(rejected, "model-item-body")
    cancelled = run(tmp, "cancel-draft", draft_steps + [drag, event(2.64, "key", name="Escape"),
                    menu(3.1, "file-save")], 3.55)
    assert absent(cancelled, "model-extrude-distance") and absent(cancelled, "model-item-body")
    assert model.read_text() == source
    tabbed = run(tmp, "confirm-tab", typing + [event(2.63, "key", name="Tab")], 3.2)
    assert absent(tabbed, "model-extrude-distance") and element(tabbed, "model-item-body")
    outside = [event(2.63, "tap", x=cx + 175, y=cy + 125)]
    clicked = run(tmp, "click-outside", typing + outside, 3.2)
    assert distance(clicked) == 18 and absent(clicked, "model-item-body")
    orbit_draft = event(2.88, "drag", x=cx + 175, y=cy + 125, dx=40, dy=25, dur=.28)
    orbited = run(tmp, "orbit-draft", typing + outside + [orbit_draft], 3.55)
    tip_after_orbit = center(element(orbited, "model-extrude-arrow")["rect"])
    assert math.dist(tip_after_orbit, center(element(clicked, "model-extrude-arrow")["rect"])) > 2
    pan_draft = event(3.43, "drag", x=cx + 175, y=cy + 125, dx=50, dy=-25, dur=.28, button="secondary")
    panned = run(tmp, "pan-draft", typing + outside + [orbit_draft, pan_draft, menu(3.98, "file-save")], 4.35)
    assert math.dist(center(element(panned, "model-extrude-arrow")["rect"]),
                     (tip_after_orbit[0] + 50, tip_after_orbit[1] - 25)) < 1
    assert distance(panned) == 18 and absent(panned, "model-item-body") and model.read_text() == source
    invalid_outside = [dict(t=2.1, focus_key="input"), event(2.2, "key", name="a", cmd=True),
                       event(2.3, "paste", text="-2")] + outside
    invalid = run(tmp, "reject-outside", draft_steps + invalid_outside, 3.2)
    assert element(invalid, "model-extrude-status")["text"] == "Enter a positive distance"
    assert absent(invalid, "model-item-body")
    other = tmp / "other.scadence"
    other.write_text("// scadence-model:1\n")
    switched = run(tmp, "switch-away-from-draft", draft_steps + [drag, menu(2.52, "file-open"),
                   event(2.69, "file-dialog", path=str(other)), menu(2.97, "file-open"),
                   event(3.14, "file-dialog", path=str(model))], 3.75)
    assert absent(switched, "model-extrude-distance") and absent(switched, "model-item-body")
    assert model.read_text() == source

    # An active offset sketch supplies the box plane, even after orbiting in placement mode.
    elevated = source.replace("sketch({ drawings:", "sketch({ plane: plane({ origin: [0,0,4], directions: XY_DIRECTIONS }), drawings:")
    model.write_text(elevated)
    armed = start + [event(.7, "tap", x=cx, y=cy), tap(.85, "model-solids"), tap(1., "model-box"),
                     event(1.17, "drag", x=cx + 100, y=cy + 90, dx=25, dy=-12, dur=.24)]
    unplaced = run(tmp, "arm-box", armed + [menu(1.65, "file-save")], 2.1)
    assert absent(unplaced, "model-item-body") and model.read_text() == elevated
    position = project(rect, [24, -10, 4], -.25, -.77)
    placed = run(tmp, "place-box", armed + [event(1.62, "tap", x=position[0], y=position[1]),
                 menu(2.08, "file-save")], 2.7)
    box_source = model.read_text()
    match = re.search(r"box\(\{ at: \[([^]]+)\]", box_source)
    assert match and math.dist([float(v) for v in match.group(1).split(",")], [24, -10, 4]) < .2
    assert "result:" not in box_source and box_source.index("const body_1 = box") < box_source.index("view(")
    assert element(placed, "model-item-body")

    model.write_text(source)
    edge_on = run(tmp, "edge-on-box", start + [tap(.66, "model-solids"), tap(.85, "model-box"),
                  event(1.09, "drag", x=cx + 100, y=cy + 90, dx=0, dy=65, dur=.24),
                  event(1.49, "tap", x=cx, y=cy), menu(1.85, "file-save")], 2.3)
    assert element(edge_on, "model-placement-hint")["text"] == "Orbit to see the placement plane"
    assert absent(edge_on, "model-item-body") and model.read_text() == source
    first_point = start + [tap(.69, "model-item-sketch"),
                           tap(1.02, "model-sketch-line"), event(1.19, "tap", x=cx - 30, y=cy)]
    one_point = run(tmp, "first-line-point", first_point + [menu(1.44, "file-save")], 1.9)
    assert element(one_point, "sketch-tool-hint")["text"] == "Click the end point."
    assert model.read_text() == source
    line_cancelled = run(tmp, "cancel-line", first_point + [event(1.4, "key", name="Escape"),
                          event(1.63, "key", name="Escape"), menu(2.0, "file-save")], 2.35)
    assert absent(line_cancelled, "sketch-tool-hint") and model.read_text() == source

print("Viewport actions: contextual rail, oblique picking, drag/type/commit/cancel, Box placement, and Line cancellation")
