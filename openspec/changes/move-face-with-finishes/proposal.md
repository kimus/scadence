## Why

Dragging a finished face today extrudes or trims its current surface. That is useful for forming a ledge, but it does not resize the original body or bring its chamfers and fillets along. The same resize should work from the rounded parts of an outline and from the walls of a slot.

## What Changes

- Default a supported solid-face or rounded-handle drag to **Move Face**. Keep **Extrude Face** available for extending the finished surface; sketch-region Extrude is unchanged.
- Resize the underlying solid and replay its supported finishes with their original amounts. On a slotted block this includes its outer bevels and the bevel around the opening.
- Support axis-aligned box and rectangular-extrusion extents, rounded-rectangle outlines, and straight walls and rounded ends of supported slots, both positive and as through-openings. A rounded patch acts as a resize handle for the underlying shape, not an independently translated face or a radius control.
- Keep the opposite side fixed for a single move and keep the center fixed when both opposing sides resize together. Preserve slot width and end radius on length changes; recompute the semicircular radius for an explicit width change. Preserve rounded-rectangle corner radii.
- Store the move as one editable History step, without rewriting the driving sketch. Sketches attached to the moved logical face translate without stretching where the attachment can be preserved unambiguously. Keep invalid drafts open with a specific reason rather than deleting finishes, closing an opening, or guessing a new reference.

## Capabilities

### New Capabilities

- `move-face-with-finishes`: Source-backed resizing of supported finished bodies and slot features, with logical drag handles and finish replay.

### Modified Capabilities

None published. Existing explicit Extrude Face retains its source semantics. The new capability defines which drag starts Move Face instead.

## Impact

Touches solid and round-face picking, viewport drafts, `.scadence` operation parsing and History, resolved sketch/solid profiles, finish validation and replay, and named-face attachments. Use a slotted block like the user's model as the primary acceptance fixture; do not modify their local file. Arbitrary curved-face deformation, imported meshes, arbitrary topology changes, and generalized blends are out of scope.
