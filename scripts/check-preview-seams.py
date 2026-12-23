#!/usr/bin/env python3
"""macOS pixel regression for face seams at different camera angles and zooms."""

import math
from pathlib import Path
import struct
import subprocess
import tempfile

from edge_checks import event, item, project, run, tap


def pixels(tmp, image, viewport):
    bmp = tmp / "pixels.bmp"
    subprocess.run(["sips", "-s", "format", "bmp", str(image), "--out", str(bmp)],
                   capture_output=True, check=True)
    rgb = bmp.read_bytes()
    offset, = struct.unpack_from("<I", rgb, 10)
    w, h, _, bpp = struct.unpack_from("<iiHH", rgb, 18)
    assert bpp == 32
    sx, sy = w / viewport[0], abs(h) / viewport[1]

    def luminance(x, y):
        x, y = round(x*sx), round(y*sy)
        if h > 0:
            y = h - 1 - y
        i = offset + (y*w + x)*4
        return sum(rgb[i:i+3]) / 3

    return luminance


def contrast(luminance, point_at):
    a, b = point_at(9), point_at(21)
    length = math.hypot(b[0]-a[0], b[1]-a[1])
    nx, ny = (a[1]-b[1])/length, (b[0]-a[0])/length
    samples = []
    for i in range(25):
        x, y = point_at(9 + i/2)
        nearby = min(luminance(x+nx*d, y+ny*d) for d in (-1, -.5, 0, .5, 1))
        background = max(luminance(x-s*nx, y-s*ny) for s in (-4, 4))
        samples.append(background-nearby)
    return samples


def open_model(path):
    return [dict(t=.15, menu="file-open"), event(.35, "file-dialog", path=str(path)),
            tap(.72, "model-items-close")]


def camera(yaw, pitch, zoom):
    return [event(.88, "drag", x=1030, y=596, dx=(yaw+.5)*100, dy=(pitch+.65)*100, dur=.22),
            event(1.25, "wheel", x=750, y=435, dy=200*math.log(zoom)),
            event(1.52, "move", x=100, y=720)]


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    viewport = (1280, 800)
    snapshots = Path("target/seams-matrix")
    snapshots.mkdir(exist_ok=True)
    angles = [(-.5, -.65), (.32, -1.44), (-1.36, -.14)]
    zooms = [.72, 1.24, 1.83]
    for kind in ("chamfer", "fillet"):
        model = Path(f".data/example/{kind}-box.scadence").resolve()
        for ai, (yaw, pitch) in enumerate(angles):
            for zi, zoom in enumerate(zooms):
                name = f"{kind}-{ai}-{zi}"
                image = snapshots / f"{name}.png"
                elements = run(tmp, name, open_model(model) + camera(yaw, pitch, zoom), 1.83, str(image))
                rect = item(elements, "preview-surface")["rect"]
                lum = pixels(tmp, image, viewport)
                for y, z in [(2, 10), (0, 8)]:
                    def point(x):
                        return project(rect, (x, y, z), (15, 10, 5), math.hypot(15, 10, 5), pitch, yaw, zoom)
                    samples = contrast(lum, point)
                    assert min(samples) > 25, (name, (y, z), [round(n) for n in samples])

    # Recheck at 3840×2160 physical pixels with a magnified model.
    large = (1920, 1080)
    model = Path(".data/example/fillet-box.scadence").resolve()
    image = snapshots / "fillet-large-zoom.png"
    yaw, pitch, zoom = (-1.36, -.55, 1.83)
    elements = run(tmp, "wide-zoom", open_model(model) + camera(yaw, pitch, zoom), 1.83, str(image), size=large)
    rect = item(elements, "preview-surface")["rect"]
    lum = pixels(tmp, image, large)

    def large_point(x):
        return project(rect, (x, 2, 10), (15, 10, 5), math.hypot(15, 10, 5), pitch, yaw, zoom)

    assert min(contrast(lum, large_point)) > 25, "large viewport seam was not continuous"

    # A square model should still be square in Top view at a wide window size,
    # even with the Code divider narrowing the actual preview render target.
    pegboard = Path(".data/example/skadis-pegboard.scadence").resolve()
    image = snapshots / "pegboard-large-top.png"
    pose = [event(1.16, "drag", x=1030, y=596, dx=50, dy=-110, dur=.24),
            event(1.52, "move", x=100, y=720)]
    elements = run(tmp, "wide-top", open_model(pegboard) + [tap(.89, "model-code")] + pose,
                   1.83, str(image), size=large)
    x, y, w, h = item(elements, "preview-surface")["rect"]
    cx, cy = x+w/2, y+h/2
    lum = pixels(tmp, image, large)
    steps = range(-math.ceil(.32*min(w,h)), math.ceil(.32*min(w,h))+1)
    horizontal = [i for i in steps if lum(cx+i, cy) > 90]
    vertical = [i for i in steps if lum(cx, cy+i) > 90]
    widths = max(horizontal)-min(horizontal), max(vertical)-min(vertical)
    assert max(widths) > 250 and abs(widths[0]-widths[1]) <= 2, widths

    # The upper slab covers the same projected seam completely from Top. No dark
    # stroke should bleed through it even when the lower model is in the scene.
    project_dir = tmp / "occlusion"
    project_dir.mkdir()
    model = project_dir / "occluded.scadence"
    original = Path(".data/example/fillet-box.scadence").read_text()
    model.write_text(original + "\nconst cover = box({ at: [-5,-5,12], size: [40,30,4] });\n")
    image = snapshots / "occluded.png"
    yaw, pitch, zoom = -.5, -math.pi/2, 1.
    elements = run(tmp, "hidden-seam", open_model(model) + camera(yaw, pitch, zoom), 1.83, str(image))
    rect = item(elements, "preview-surface")["rect"]
    lum = pixels(tmp, image, viewport)

    def hidden_point(x):
        return project(rect, (x, 2, 10), (15, 10, 8), math.hypot(20, 15, 8), pitch, yaw, zoom)

    assert max(contrast(lum, hidden_point)) < 8, "the lower seam bled through the slab"

    # Follow the same grid line from the foreground to the horizon.
    pitch = -.36
    new = [dict(t=.15, menu="file-new"), tap(.45, "model-items-close")]
    after_sketch = new + [tap(.72, "model-sketch"), event(.99, "key", name="Enter"),
                          tap(1.24, "sketch-exit"),
                          event(1.50, "drag", x=1030, y=596, dx=0, dy=(pitch+math.pi/2)*100, dur=.22)]
    for name, steps in [("grid-horizon", new + camera(0, pitch, 1.)),
                        ("grid-after-sketch", after_sketch)]:
        image = snapshots / f"{name}.png"
        elements = run(tmp, name, steps, 2.05, str(image), orthographic=False)
        rect = item(elements, "preview-surface")["rect"]
        lum = pixels(tmp, image, viewport)

        def grid_sample(x, y):
            cx, cy = project(rect, (x, y, 0), (0, 0, 0), 50, pitch, 0, 1, 50)
            line = max(lum(cx+dx, cy) for dx in (-.5, 0, .5))
            background = lum(cx+3, cy)
            return line-background, background

        near, middle, far = [grid_sample(20, y)[0] for y in (22.5, 122.5, 242.5)]
        assert near > middle > far and near > 8 and far < 2, (name, near, middle, far)
        fine, bg = grid_sample(22, 22.5)
        assert abs(bg - 26) < 1 and 2 < fine < near, (name, fine, near, bg)
        assert grid_sample(22, 122.5)[0] < middle

print("Preview: continuous seams, 4K zoom and Top-view proportions, occlusion, and grid fading toward the horizon")
