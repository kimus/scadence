## Why

Scadence has sketch topology, snapping, and region Extrude, but drawing starts through separate contextual actions. A dedicated Sketch workspace would make the active plane and drawing tool obvious, let users add several drawings without restarting the workflow, and make the path from an empty model to an extruded part discoverable.

## What Changes

- Start Modeling with **Sketch** and **Solids** entries. Put **Box** under Solids and keep operations such as Extrude contextual.
- Introduce an explicit XY Sketch workspace. A face-on XY view can enter directly; an oblique view asks the user to confirm the supported XY plane. An explicitly selected existing XY or offset-XY sketch opens for editing. Merely entering or exiting sketching does not modify source.
- Offer **Line (L)** and **Center Rectangle (R)**. Highlight the armed tool with a white button, show the rectangle’s mode under its label, and use short floating instructions at the top center. Show live width and height for rectangles and allow exact numeric entry.
- Use orange drafts and blue unfilled finished geometry while sketching. Show snap markers, including the local origin, only while editing with Snap on. On exit, hide the markers and restore closed-region fill and direct Extrude.
- Defer XZ/YZ, Space-to-face and attached planes, additional Rectangle modes, visual Slot placement, and guide snapping.

## Capabilities

### New Capabilities

- `sketch-workspace`: A dedicated native XY sketching workflow with tool shortcuts, exact rectangles, and a direct handoff to solid modeling.

### Modified Capabilities

None.

## Impact

Touches the native viewport toolbar, placement state, sketch overlays, snapping, and source edit paths. Keeps existing `.scadence` sketch and drawing syntax and leaves ordinary `.scad` behavior unchanged. The interaction reference is `docs/modeling-workflow.md`.
