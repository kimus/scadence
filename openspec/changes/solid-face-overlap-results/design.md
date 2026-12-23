## Context

Solid-face Extrude accepts signed distances and can already resize supported boxes and sketch-extrusion caps. Its legacy New Body option creates a separate slab for a positive pull, even without an overlap. Existing Subtract and Intersect operations take explicit source operands; they keep the cutter by default. There is no source-backed Union operation yet.

## Goals / Non-Goals

**Goals:** Keep face movement and result selection independent; detect true overlap with one other visible body; preview and save an explicit result while preserving source identity and Undo.

**Non-goals:** A multi-neighbor Boolean workflow, a standalone Union toolbar tool, curved-face offset, new selectable face types, face-to-plane attachment, and changes to sketch-region Extrude or the meaning of older saved statements.

## Decisions

- **Resize first.** Generate the draft as an in-place signed face movement of the selected solid before considering any other body. Preserve its ID, name, and visibility. Do not select Subtract because of a negative distance. Keep the existing arrow, compact −/+ distance field, adaptive drag snap, and confirmation gestures.
- **Detect shared material, not proximity.** Use current visible bodies other than the resized target as candidates. An AABB overlap may reject impossible pairs but SHALL NOT establish an overlap. Check the actual intersection with the existing OpenRSCAD/Manifold engine and require positive volume above a documented geometry tolerance. A coincident face, edge contact, and disjoint solids with overlapping bounds do not count. Use the existing draft render worker and revision guards so a slow answer from a previous drag or tab cannot update the current control.
- **One explicable result group.** Show compact, accessible icon segments in this order: New Body, Union, Intersect, Subtract. Show a short tooltip/accessible name for each and distinguish the selected segment without adding separate Apply/Cancel buttons. Default to Union when one new neighbor is detected. Keep a user's explicit selection as long as that same neighbor remains eligible, including when drag direction changes. If overlap disappears, hide the group and preview an ordinary resize. If multiple bodies overlap, show a hint and allow a resize without a Boolean rather than automatically consuming any of them.
- **Define the operands and ownership.** For this solid-face workflow, New Body means keep the resized solid separate from its neighbor; it does not duplicate the original or create an overlapping slab. Union consumes both inputs and retains the resized body's item ID. Intersect retains only the shared volume and consumes both inputs using explicit source semantics, without changing the existing default behavior of standalone Intersect. Subtract uses the resized body as target and the neighbor as cutter; the neighbor stays unchanged and keeps its ID and visibility. Name the affected neighbor in the draft UI so destructive results are not surprising.
- **Commit the preview, not a guess.** Preview the chosen result in place, showing or hiding the neighbor as the selected mode requires. Enter, Tab, or an outside click confirms only an up-to-date successful draft. If overlap or result calculation is pending or fails when confirming, keep the draft open and explain the blocker rather than guessing; Escape still discards everything. Save the resize and any Boolean as explicit declarations before `view(...)` in a single undoable edit. History may show both declarations. On rebuild, operands follow their named bindings; do not reselect a different neighbor. Keep existing positive slab syntax valid for files written before this change.

## Risks / Trade-offs

- Treating contact as overlap could unexpectedly merge neighbors. Test touching faces, overlapping bounding boxes without shared volume, and actual penetration.
- A union or intersection can remove an Items row. Preserve the target's stable ID and use the exact previewed operands, and test that Undo restores both originals.
- Overlap probes can outlast a drag or tab switch. Coalesce work through the existing worker and guard preview and commit with the same revision and selected mode.
