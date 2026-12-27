"""Helpers for the native box-edge viewport checks."""

import json
import math
import subprocess

def event(t, kind, **values):
    return dict(t=t, type=kind, **values)


def tap(t, key):
    return event(t, "tap", key=key)


def click(t, point):
    return event(t, "tap", x=point[0], y=point[1])


def key(t, name, **mods):
    return event(t, "key", name=name, **mods)


def field(t, name, value):
    return [dict(t=t, focus_key=name), key(t + .12, "a", cmd=True),
            event(t + .21, "paste", text=value), key(t + .33, "Enter")]


def orthographic_fixture(steps):
    """Legacy modeling fixtures exercise exact orthographic viewport positions."""
    pending_open = False
    result = []
    for step in steps:
        result.append(step)
        if step.get("menu") == "file-open":
            pending_open = True
        if pending_open and step.get("type") == "file-dialog":
            pending_open = False
            if step.get("path"):
                result.append(dict(t=step["t"]+.12, menu="view-orthographic"))
        if step.get("menu") == "file-new":
            result.append(dict(t=step["t"]+.12, menu="view-orthographic"))
    return sorted(result, key=lambda step: step["t"])


def run(tmp, name, steps, seconds, snap=None, size=None, orthographic=True, *, video=None):
    script = tmp / f"{name}.json"
    tree = tmp / f"{name}.tree"
    script.write_text(json.dumps(orthographic_fixture(steps) if orthographic else steps))
    fps = 30 if video else 60
    command = ["target/debug/scadence", "--script", str(script), "--realtime", "--frames",
               str(int(seconds * fps)), "--tree", str(tree)]
    if video:
        command += ["--video", str(video), "--fps", str(fps)]
    if snap:
        command += ["--snap", snap]
    if size:
        command += ["--size", f"{size[0]}x{size[1]}"]
    result = subprocess.run(command, capture_output=True, timeout=180 if video else max(24, seconds + 10))
    stderr = result.stderr.decode()
    assert result.returncode == 0, stderr
    warnings = [line for line in stderr.splitlines() if
                ("focusable button has no name" in line and "preview-surface" in line) or
                ("unkeyed sibling shift" in line and any(k in line for k in ("project-tabs", "model-action-rail")))]
    assert not warnings, (name, warnings)
    return json.loads(tree.read_text())["elements"]


def item(elements, name):
    return next(e for e in elements if e.get("key") == name)


def absent(elements, name):
    return not any(e.get("key") == name for e in elements)


def selection(elements):
    return item(elements, "model-solid-selection")["text"]


def project(rect, point, center=(-2.5, 1, 8), radius=math.hypot(35.5, 8, 8), pitch=-.65,
            yaw=-.5, zoom=1., fov=0.):
    x, y, w, h = rect
    a, b, z = [p - c for p, c in zip(point, center)]
    sy, cy = math.sin(yaw), math.cos(yaw)
    sp, cp = math.sin(pitch), math.cos(pitch)
    depth = cp * (sy*a + cy*b) + sp*z
    weight = 1 + .84 * math.tan(math.radians(fov)/2) * min(zoom, 1.) * depth / radius
    scale = .42 * zoom * min(w, h) / (radius * weight)
    return x + w / 2 + (cy*a - sy*b)*scale, y + h / 2 - (cp*z - sp*(sy*a + cy*b))*scale
