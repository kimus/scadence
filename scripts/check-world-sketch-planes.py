#!/usr/bin/env python3
"""macOS viewport checks for the three source-backed world sketch planes."""

import math
import struct
import subprocess
import tempfile
from pathlib import Path

from edge_checks import absent, click, event, item, key, project, run, tap


def pixel_reader(tmp, image):
    bmp = tmp / "grid.bmp"
    subprocess.run(["sips", "-s", "format", "bmp", str(image), "--out", str(bmp)],
                   capture_output=True, check=True)
    rgb = bmp.read_bytes()
    offset, = struct.unpack_from("<I", rgb, 10)
    w, h, _, bpp = struct.unpack_from("<iiHH", rgb, 18)
    assert bpp == 32

    def value(x, y):
        x, y = round(x*w/1280), round(y*abs(h)/800)
        if h > 0:
            y = h - 1 - y
        i = offset + (y*w+x)*4
        return sum(rgb[i:i+3]) / 3

    return value


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    chooser = [dict(t=.15, menu="file-new"), tap(.62, "model-sketch")]
    idle_png = tmp / "idle.png"
    idle = run(tmp, "world-tiles", chooser, 1.0, str(idle_png))
    rect = item(idle, "preview-surface")["rect"]
    for name in ("XY", "XZ", "YZ"):
        assert item(idle, "sketch-plane-" + name.lower())["label"] == name + " Plane"
    bx, by, bw, bh = item(idle, "sketch-plane-xz")["rect"]
    cx, cy = bx+bw/2, by+bh/2
    hovered_png = Path("target/world-sketch-planes.png")
    hovered = run(tmp, "preview-xz", chooser + [event(.96, "move", x=cx, y=cy)], 1.3, str(hovered_png))
    assert item(hovered, "view-cube")["label"] == item(idle, "view-cube")["label"]
    assert item(hovered, "app-title")["text"] == item(idle, "app-title")["text"]
    before, during = pixel_reader(tmp, idle_png), pixel_reader(tmp, hovered_png)
    assert during(cx, cy) > before(cx, cy) + 10
    gx, gy = project(rect, (20, 0, 33), (0, 0, 0), 50, fov=50)
    assert max(during(gx+d, gy) for d in (-.6, 0, .6)) > max(before(gx+d, gy) for d in (-.6, 0, .6)) + 4
    focus_png = tmp / "focus-xz.png"
    focus = run(tmp, "focus-xz-grid", chooser + [key(.96, "Tab")], 1.3, str(focus_png))
    assert item(focus, "sketch-plane-xz")["focused"]
    focused = pixel_reader(tmp, focus_png)
    assert focused(cx, cy) > before(cx, cy) + 10

    xz = chooser + [tap(.98, "sketch-plane-xz")]
    entered = run(tmp, "enter-xz", xz, 1.32)
    assert item(entered, "sketch-active-plane")["text"] == "New Sketch · XZ"
    assert not any(e.get("key") == "sketch-plane-xz" and e.get("focusable") for e in entered)
    direct = run(tmp, "direct-xz", xz + [tap(1.25, "sketch-exit"), tap(1.55, "model-sketch")], 1.9)
    assert item(direct, "sketch-active-plane")["text"] == "New Sketch · XZ" and absent(direct, "sketch-plane-xy")
    keyboard = chooser + [key(.95, "Tab"), key(1.14, "Tab"), key(1.33, "Enter")]
    yz = run(tmp, "keyboard-yz", keyboard, 1.68)
    assert item(yz, "sketch-active-plane")["text"] == "New Sketch · YZ"

    def xz_point(u, v):
        return project(rect, (u,0,v), (0,0,0), 50, pitch=0, yaw=0)

    file = tmp / "xz.scadence"
    drawn = xz + [key(1.28, "r"), click(1.52, xz_point(6,8)), key(1.70, "Tab"),
                  event(1.84, "paste", text="14"), key(1.99, "Tab"),
                  event(2.15, "paste", text="10"), key(2.32, "Enter"), key(2.57, "Escape")]
    extruded = run(tmp, "extrude-xz", drawn + [click(2.86, xz_point(4,7)), tap(3.12, "model-extrude"),
        key(3.45, "Enter"), dict(t=3.78, menu="file-save"), event(3.98, "file-dialog", path=str(file))], 4.52)
    code = file.read_text()
    assert "directions: XZ_DIRECTIONS" in code and "at: [-1, 3], size: [14, 10]" in code, code
    assert 'extrude(sketch_1.face(' in code, code
    assert item(extruded, "model-item-body") and absent(extruded, "source-editor")

    offset = tmp / "offset.scadence"
    offset.write_text('''// scadence-model:1
const profile = sketch({ plane: plane({ origin: [3,14,8], directions: YZ_DIRECTIONS }),
  drawings: [rectangle({ at: [3,5], size: [15,20] })] });
''')
    reopen = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(offset)),
              tap(.85, "model-item-sketch"), key(1.39, "l")]
    offset_view = run(tmp, "offset-plane", reopen, 1.72)
    assert item(offset_view, "sketch-active-plane")["text"].endswith(" · YZ")
    r = item(offset_view, "preview-surface")["rect"]

    def yz_point(y, z):
        return project(r, (3,y,z), (0,0,0), 50, pitch=0, yaw=-math.pi/2)

    run(tmp, "offset-line", reopen + [click(1.67, yz_point(14.2,8.3)), click(1.98, yz_point(26,8)),
        dict(t=2.4, menu="file-save")], 2.85)
    code = offset.read_text()
    assert code.count(" = sketch(") == 1 and "from: [0,0], to: [12,0]" in code, code

print("World planes: unlabeled tiles, hover grid, click and keyboard entry, XZ rectangle and Extrude, YZ offset and snapping")
