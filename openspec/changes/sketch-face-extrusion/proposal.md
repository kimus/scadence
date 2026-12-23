## Why

Scadence can draw multiple shapes on one sketch, but Extrude currently requires exactly one closed drawing. A sketch should work like a sheet of paper: a line can divide a slot into two selectable areas without forcing the user to create another sketch or losing the original full-slot extrusion.

## What Changes

- Add a straight sketch line and recognize enclosed sketch faces made from lines and existing rectangle and slot boundaries.
- Let users select one or more faces in the viewport for Extrude, and save that selection as geometry-linked boundary references in Scadence Script. A sketch remains one History step.
- Keep an Extrude valid through dimension changes or internal subdivisions if its selected boundary still resolves. If the boundary disappears, report the error on Extrude, keep the current sketch editable, and let the user reselect in place.
- Verify a complete slot and a half-slot extrusion from one sketch: both follow resizing, but only the half-slot fails if its divider is removed.

## Capabilities

### New Capabilities

- `sketch-face-extrusion`: Sketch face picking, source-backed boundary selections, and recoverable Extrude diagnostics. This extends the completed but unpublished code-first pegboard capability; that change is not rewritten.

### Modified Capabilities

None published.

## Impact

Touches `.scadence` parsing and evaluation, native sketch overlays and selection, Extrude History, and preview diagnostics. Existing single-profile Extrude and ordinary `.scad` remain supported. Arbitrary solid face selection, a literal-coordinate face shorthand, a headless listing command, and migration of the SKÅDIS example to one sketch are separate work. The Parameters change is untouched.
