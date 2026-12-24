## Why

Make selected box faces and sketch-extrusion caps usable in the viewport through the interactive Extrude tool and named face references that survive source edits.

## What Changes

- Offer Extrude for one selected solid face. Support full box faces and connected sketch-extrusion caps; explain unsupported faces on click. Reuse the normal-aligned arrow, editable distance, transient preview, and shared confirmation and Escape cancellation flow.
- Extrude outward with **Add to Body** as the solid-face default. Preserve the target's stable item ID, name, and visibility. Offer **New Body** explicitly and leave the input unchanged in that mode.
- Keep **New Body** as the sketch Extrude default. Leave unsupported face and mixed selections clearly distinguishable without guessing operands.
- Save a named face reference, not a render triangle or a temporary patch ID, so resizing the box or sketch profile rebuilds the extrusion.

## Capabilities

### New Capabilities

- `solid-face-extrude`: Source-backed outward extrusion from named box faces and sketch-extrusion caps, with a viewport result-mode control for Add to Body or New Body.

### Modified Capabilities

None published. This builds on the completed viewport selection and interactive Extrude changes.

## Impact

Touches solid-face resolution and Scadence lowering, stable body identity propagation, and the native action rail and draft preview. Existing sketch Extrude and Split syntax remain valid. Arbitrary solid faces, inward cuts, mixed-face extrusion, edge selection, Chamfer, and the original SKÅDIS migration are out of scope.
