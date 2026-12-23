## Why

Prove that Scadence Script can author a real parametric part before building new viewport tools. A SKÅDIS-style pegboard exercises sketches, repeated solids, and editable subtraction with a measurable rebuild.

## What Changes

- Add plane-owned sketches, rounded rectangles, straight slots, and extrusion from a sketch with one closed profile.
- Add Linear Pattern for solid bodies. Use two ordinary patterns and two Subtract steps for the alternating rows; no stagger option is needed.
- Ship a new `.scadence` example. Verify that changing `holes_x` from `5` to `6` changes its width from 200 to 240 mm and its open slots from 50 to 60 across 10 rows.
- Show the code-authored steps in History and preserve body identity and visibility across edits and reopen. Keep current viewport tools working; authoring this model entirely in the viewport is the next milestone.

## Capabilities

### New Capabilities

- `visual-modeling`: Extend the modeling workflow with plane-owned profiles, solid linear patterns, and the code-first pegboard example. The completed but unarchived `visual-modeling-spike` has no published baseline spec; these additive requirements use its capability path.

### Modified Capabilities

None published.

## Impact

Touches the Scadence parser and SCAD lowering, per-item preview and History, the example library, and geometry and UI checks. OpenRSCAD remains the only geometry engine. The original `.scad` is untouched; chamfers, bezel, rear reinforcement, mounting details, and full geometry and parameter parity are out of scope.
