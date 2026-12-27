#!/usr/bin/env python3
"""Build a 50-slot pegboard in the native UI, starting from a blank document."""

import argparse
import math
from pathlib import Path
from shutil import which

from edge_checks import absent, click, event, field, item, key, project, run, tap


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--movie', action='store_true', help='also record the UI replay to target/pegboard-ui/pegboard.mp4')
args = parser.parse_args()
if args.movie and not which('ffmpeg'):
    parser.error('--movie requires ffmpeg on PATH')

out = Path('target/pegboard-ui').resolve()
out.mkdir(exist_ok=True)
video = out / 'pegboard.mp4' if args.movie else None
project_dir = out / 'project'
project_dir.mkdir(exist_ok=True)
model = project_dir / 'pegboard.scadence'
model.unlink(missing_ok=True)
start = [dict(t=.15, menu='file-new'), tap(.62, 'model-sketch'), key(.98, 'Enter')]
aligned = run(out, 'align', start, 1.35, orthographic=False)
rect = item(aligned, 'preview-surface')['rect']
center = (0, 0, 2)
radius = math.hypot(100, 100, 2)
plate_zoom_scroll = -210


def xy(x, y):
    return project(rect, (x, y, 0), center, radius, pitch=-math.pi / 2, yaw=0)


def perspective(t):
    return event(t, 'double-click', key='view-cube')


def solid_point(x, y, fitted=True):
    # Entering a new XY sketch centers the frame on the plane; Fit sets its radius.
    return project(rect, (x, y, 0), (0, 0, 0), radius if fitted else 50,
                   zoom=1 if fitted else math.exp(plate_zoom_scroll * .005), fov=50)


def slot(t, x, y):
    # Use snapped points to orient the slot, then type its exact dimensions.
    return [tap(t, 'model-slot'), click(t+.22, xy(x, y)), click(t+.46, xy(x, y+10)),
            dict(t=t+.68, focus_key='sketch-width'), event(t+.79, 'paste', text='5'),
            dict(t=t+.91, focus_key='sketch-height'), event(t+1.02, 'paste', text='15'),
            key(t+1.16, 'Enter'), tap(t+1.54, 'sketch-exit'),
            perspective(t+1.68), click(t+1.92, solid_point(x, y)),
            tap(t+2.16, 'model-extrude'), key(t+2.54, 'Enter')]


def repeat(t, seed):
    return [tap(t, f'model-item-{seed}'), tap(t+.25, 'model-linear-pattern')] + \
        field(t+.52, 'model-pattern-count-0', '5')[:-1] + field(t+1.02, 'model-pattern-spacing-0', '40')[:-1] + \
        field(t+1.52, 'model-pattern-count-1', '5')[:-1] + field(t+2.02, 'model-pattern-spacing-1', '40')[:-1] + \
        [dict(t=t+2.44, focus_key='model-pattern-spacing-2'), key(t+2.53, 'Tab')]


cx, cy = xy(0, 0)
# Fit needs a solid; zoom out before drawing the large initial plate.
plate = start + [event(1.13, 'wheel', x=cx, y=cy, dy=plate_zoom_scroll),
                 key(1.25, 'r'), click(1.50, (cx, cy)), key(1.76, 'Tab'),
                 event(1.91, 'paste', text='200'), key(2.07, 'Tab'), event(2.22, 'paste', text='200'),
                 key(2.40, 'Enter'), tap(2.72, 'sketch-exit'), perspective(2.88),
                 click(3.10, solid_point(20, 0, False)),
                 tap(3.34, 'model-extrude')] + field(3.59, 'input', '4')
first_slot = plate + [dict(t=4.34, menu='view-fit'), tap(4.60, 'model-item-eye-body'),
                      tap(4.83, 'model-item-eye-sketch'), tap(5.10, 'model-sketch'),
                      tap(5.36, 'sketch-plane-xy')] + slot(5.60, -90, -90)
first = first_slot + repeat(8.68, 'body_2')

second = first + [tap(11.92, 'model-item-eye-pattern_3'), tap(12.23, 'model-sketch'),
                  tap(12.49, 'sketch-plane-xy')] + slot(12.73, -70, -70)
second += repeat(15.80, 'body_3')
finished = second + [tap(18.86, 'model-item-eye-body'), tap(19.43, 'model-item-body'),
                     tap(19.66, 'model-subtract'), tap(19.90, 'model-subtract-cutter-pattern_4'),
                     tap(20.37, 'model-subtract'), tap(20.61, 'model-subtract-cutter-pattern_3')]
finished += [tap(21.27, 'model-item-eye-pattern_4'), tap(21.53, 'model-item-eye-sketch_2'),
             tap(21.79, 'model-item-eye-sketch_3'),
             dict(t=22.16, menu='file-save'), event(22.40, 'file-dialog', path=str(model))]
finished += [click(22.78, (cx+235, cy+225)),
             event(23.05, 'drag', x=cx+110, y=cy+120, dx=24, dy=-20, dur=.32),
             event(23.48, 'move', x=100, y=710)]
view = run(out, 'pegboard', finished, 27.1, str(out / 'pegboard.png'),
           orthographic=False, video=video)
assert absent(view, 'source-editor') and item(view, 'model-item-body')
code = model.read_text()
assert 'size: [200, 200]' in code and 'distance: 4' in code, code
assert code.count('width: 5, length: 15, angle: 90') == 2, code
assert 'extrude(sketch_2.face(' in code and 'extrude(sketch_3.face(' in code, code
assert code.count('count: 5, spacing: 40') == 4 and code.count(' = pattern(') == 2, code
assert 'subtract(body_1, pattern_4)' in code and 'subtract(result_1, pattern_3)' in code, code
assert all(f'{name}: {{ visible: false }}' in code for name in ('pattern_3', 'pattern_4')), code
assert any((e.get('text') or '').startswith('Rendered ') for e in view)
print(f'UI-only pegboard: 200 × 200 mm, 50 staggered slots, saved to {model}')
if video:
    print(f'Movie: {video}')
