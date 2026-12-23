## Why

Scadence can select faces and whole bodies, but it cannot yet select edges or bevel them in the viewport. A first Chamfer tool will let users ease several sharp box edges in one editable modeling step, without writing the geometry by hand.

## What Changes

- Add a distinct, depth-tested edge selection for straight, named edges of box-shaped bodies, including bodies made by supported box-face extrusions. Click an edge to select it; Shift-click additional edges to select them together.
- Offer Chamfer for a selection of edges on one supported body. A single equal setback applies to all selected edges and is editable in History.
- Keep the target body's ID, name, and visibility. Store geometry-linked edge references in source so compatible dimension edits and reopen preserve the operation.
- Defer arbitrary solid edges, curved edges, loop selection, and the rounded SKÅDIS bezel itself.

## Capabilities

### New Capabilities

- `straight-edge-chamfer`: Select named straight box edges in the viewport and chamfer them in one source-backed History step.

### Modified Capabilities

None.

## Impact

Touches solid hit testing and accent overlays, contextual viewport actions, the Scadence source model and History, and OpenRSCAD lowering. Does not add a geometry engine or change ordinary `.scad` behavior.
