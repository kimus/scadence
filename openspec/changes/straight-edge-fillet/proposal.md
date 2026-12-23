## Why

Chamfer replaces a sharp edge with a flat bevel. Rounded edges need a separate Fillet tool with an editable radius. The viewport already knows how to select named straight box edges, so Fillet can use the same selection.

## What Changes

- Offer **Fillet** alongside **Chamfer** for supported box-edge selections. Apply one shared radius to the selection in a single undoable History step.
- Round straight edges with a quarter-circle cross section. Support isolated edges and rounded corners where all three incident edges are selected, including an all-edge rounded box.
- Diagnose selections with exactly two incident edges at a corner rather than generating a sharp seam or silently rounding the third edge. Defer that corner transition, non-box edges, and chamfer or fillet chaining.

## Capabilities

### New Capabilities

- `straight-edge-fillet`: Round supported straight box edges with a source-backed, editable radius.

### Modified Capabilities

None.

## Impact

Reuses the viewport edge picker and named box-edge references. Adds Fillet source parsing, OpenRSCAD lowering, a radius control, and an editable History step. No new geometry dependency.
