## Why

Sketchers can already snap to short extensions, but aligning a new point to a remote endpoint or midpoint, or crossing two imaginary lines, takes extra geometry or coordinate entry. Extend the existing guide toggle so users can make these placements without changing the sketch topology or adding constraints.

## What Changes

- Briefly hover over a straight edge, endpoint, or midpoint to pick up a temporary drawing reference. Show a small pickup marker and keep at most two references per point placement.
- Snap to a picked line's extension, an axis-aligned guide through a picked point, a guide through two picked points at their exact angle, or a crossing between two guides or between a guide and a sketch line. Draw guides only as they become relevant to the cursor.
- Keep geometry snap, guide snap, and grid snap independent. Prefer existing geometry snap dots, then guide crossings, over arbitrary positions along an edge or guide. Save guide placements as exact coordinates, not reference links or constraints.
- Keep Trim, Extend, and persistent construction geometry out of scope.

## Capabilities

### New Capabilities

- `hover-sketch-guides`: Temporary hover-acquired sketch alignment references and guide crossings.

### Modified Capabilities

None. The older `sketch-snap-dots` change is not synced to a durable spec and remains untouched.

## Impact

Sketch workspace input, placement snapping and viewport feedback, native regressions, and sketch documentation. No file-format, geometry engine, solver, or dependency changes.
