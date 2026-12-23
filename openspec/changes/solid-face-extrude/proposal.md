## Why

Scadence can select a planar solid face, but the action rail offers no operation for that selection. Make selected box faces usable in the viewport by reusing the existing interactive Extrude tool and saving a face reference that survives box dimension changes.

## What Changes

- Offer Extrude for one supported named planar box face. Reuse the normal-aligned arrow, editable distance, transient preview, and explicit Apply or Cancel flow.
- Extrude outward with **Add to Body** as the solid-face default. Preserve the target's stable item ID, name, and visibility. Offer **New Body** explicitly and leave the input unchanged in that mode.
- Keep **New Body** as the sketch Extrude default. Leave unsupported face and mixed selections clearly distinguishable without guessing operands.
- Save a named face reference, not a render triangle or a temporary patch ID, so resizing the input box rebuilds the extrusion.

## Capabilities

### New Capabilities

- `solid-face-extrude`: Source-backed outward extrusion from named box faces and a viewport result-mode control for Add to Body or New Body.

### Modified Capabilities

None published. This builds on the completed viewport selection and interactive Extrude changes.

## Impact

Touches solid-face resolution and Scadence lowering, stable body identity propagation, and the native action rail and draft preview. Existing sketch Extrude and Split syntax remain valid. Arbitrary solid faces, inward cuts, mixed-face extrusion, edge selection, Chamfer, and the original SKÅDIS migration are out of scope.
