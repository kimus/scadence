#!/usr/bin/env python3
"""Exercise sketch badges, the adaptive grid, and live Shift constraints on macOS."""

import math
import struct
import subprocess
import tempfile
from pathlib import Path

from edge_checks import click, event, item, key, project, run, tap


def xy(rect, x, y, zoom=1):
    return project(rect, (x, y, 0), (0, 0, 0), 50, pitch=-math.pi / 2, yaw=0, zoom=zoom)


def save(t, path):
    return [dict(t=t, menu="file-save"), event(t + .2, "file-dialog", path=str(path))]


def verify_grid_line(tmp, image, rect):
    bmp = tmp / "grid.bmp"
    subprocess.run(["sips", "-s", "format", "bmp", str(image), "--out", str(bmp)],
                   capture_output=True, check=True)
    rgb = bmp.read_bytes()
    offset, = struct.unpack_from("<I", rgb, 10)
    w, h, _, bpp = struct.unpack_from("<iiHH", rgb, 18)
    assert bpp == 32

    def brightness(x, y):
        x, y = round(x * w / 1280), round(y * abs(h) / 800)
        if h > 0:
            y = h - 1 - y
        i = offset + (y * w + x) * 4
        return sum(rgb[i:i+3])

    # The offset origin is [9,7,3]. Local X=18 is a minor line; world X=26 is not.
    line_x, y = xy(rect, 27, -10)
    gap_x, _ = xy(rect, 26, -10)
    assert max(brightness(line_x + dx, y) for dx in [-.5, 0, .5]) > brightness(gap_x, y) + 10


with tempfile.TemporaryDirectory() as work:
    tmp = Path(work)
    start = [dict(t=.15, menu="file-new"), tap(.55, "model-sketch"), key(.86, "Enter")]
    ready = run(tmp, "grid-default", start, 1.17)
    rect = item(ready, "preview-surface")["rect"]
    for name, shortcut in [("model-sketch-line", "L"), ("model-rectangle", "R"), ("sketch-exit", "Esc")]:
        assert item(ready, name + "-shortcut")["text"] == shortcut
    assert item(ready, "sketch-grid-snap")["label"] == "Grid · 2 mm"

    center = click(1.38, xy(rect, 5.1, 3.1))
    pos = xy(rect, 13, 17, zoom=.2)
    draft = start + [key(1.16, "r"), center, event(1.60, "move", x=pos[0], y=pos[1]),
                     event(1.88, "wheel", x=pos[0], y=pos[1], dy=200 * math.log(.2))]
    zoomed = tmp / "zoomed.scadence"
    zoom_view = run(tmp, "zoom", draft + [key(2.22, "Enter")] + save(2.60, zoomed), 3.2)
    assert item(zoom_view, "sketch-grid-snap")["label"] == "Grid · 10 mm"
    assert "rectangle({ at: [2, -12], size: [8, 32] })" in zoomed.read_text(), zoomed.read_text()

    exact = tmp / "exact.scadence"
    run(tmp, "exact-on-coarse-grid", draft + [key(2.18, "Tab"), event(2.36, "paste", text="23.5"),
        key(2.53, "Tab"), event(2.70, "paste", text="11.25"), key(2.88, "Enter")] + save(3.21, exact), 3.8)
    assert "size: [23.5, 11.25]" in exact.read_text(), exact.read_text()

    sx, sy = xy(rect, 20.4, 9.7)
    square_draft = start + [key(1.15, "r"), click(1.37, xy(rect, 0, 0)),
                           event(1.61, "move", x=sx, y=sy), dict(t=1.84, hold="shift")]
    for released, expected in [(False, "[40, 40]"), (True, "[40, 20]")]:
        path = tmp / f"square-{released}.scadence"
        release = [dict(t=2.06, hold="")] if released else []
        run(tmp, f"square-{released}", square_draft + release + [key(2.23, "Enter"), dict(t=2.46, hold="")]
            + save(2.70, path), 3.3)
        assert f"size: {expected}" in path.read_text(), path.read_text()

    fixture = tmp / "offset.scadence"
    original = '''// scadence-model:1
const profile = sketch({ plane: plane({ origin: [9, 7, 3], directions: XY_DIRECTIONS }),
  drawings: { seed: line({ from: [1.25, 3.5], to: [-14, 3.5] }) } });
'''
    fixture.write_text(original)
    open_offset = [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(fixture)),
                   tap(.74, "model-item-sketch"), tap(.98, "model-sketch")]
    grid_image = Path("target/sketch-placement-grid.png")
    offset = run(tmp, "offset", open_offset, 1.40, str(grid_image))
    offset_rect = item(offset, "preview-surface")["rect"]
    verify_grid_line(tmp, grid_image, offset_rect)
    start_line = open_offset + [key(1.30, "l"), click(1.52, xy(offset_rect, 10.25, 10.5))]
    run(tmp, "off-grid-shift-line", start_line + [dict(t=1.73, hold="shift"),
        click(1.95, xy(offset_rect, 21, 14)), dict(t=2.16, hold=""), dict(t=2.52, menu="file-save")], 3.0)
    code = fixture.read_text()
    assert 'from: { edge: "seed.line", t: 0 }, to: [11.25,3.5]' in code, code

    fixture.write_text(original)
    run(tmp, "grid-off-geometry-on", open_offset + [tap(1.25, "sketch-grid-snap"), key(1.46, "l"),
        click(1.69, xy(offset_rect, 10.25, 10.5)), click(1.93, xy(offset_rect, 22.25, 15.5)),
        dict(t=2.34, menu="file-save")], 2.85)
    code = fixture.read_text()
    assert 'from: { edge: "seed.line", t: 0 }, to: [13.25,8.5]' in code, code

print("Sketch placement: dim keycaps, offset grid pixels, adaptive snapping, independent toggles, Shift, and exact dimensions")
