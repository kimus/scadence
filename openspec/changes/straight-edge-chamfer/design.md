## Context

The viewport welds the evaluated mesh to draw feature edges and pick planar faces. Those mesh indices are transient. Source-backed box faces already use names for the six sides and resolve against evaluated box extents, including results of supported face extrusions. Chamfer needs the same split between viewport topology and persistent references.

## Goals / Non-Goals

**Goals:** Depth-tested selection of more than one named box edge; one equal-distance Chamfer step with editable History, stable identity, and OpenRSCAD rendering.

**Non-goals:** Arbitrary mesh edges, chamfer chaining on non-box results, variable distances, curved edges, Select Loop, and beveling the rounded pegboard.

## Decisions

- **Select edges without a new mode.** Use a small hit band in viewport points around supported feature edges. Give a visible candidate precedence over its adjoining face while inside the band. Rank by closest screen distance, then camera depth. Compare the candidate at its projected point against the existing nearest solid hit; hidden bodies and obscured edges cannot claim the pointer. Keep edge hover and selection cyan and retain the established face, body, sketch, and double-click gestures. Shift-click toggles an edge; the action rail offers Chamfer only for an edge-only selection on one supported body.
- **Name the adjacent box faces, not a mesh segment.** Use `const eased = chamfer(block, { edges: [block.edge("top", "front"), block.edge("top", "right")], distance: 2 });`. Canonicalize each face pair and generated list order; reject duplicate edges, same-axis faces, or a reference to another target. Resolve inputs using box extents at rebuild time. Consume the target and inherit its stable item ID. The chamfered result is not box-shaped and does not expose named box faces or edges, but remains usable by operations accepting generic solids.
- **Cut every edge from the same original box.** Lower the operation as an OpenSCAD difference against the union of triangular-prism cutters positioned along the selected edges. Use proper overlap at the outer surfaces and ends; let OpenRSCAD evaluate the cut. Equal setback means the specified distance measured along each adjacent face, not the width of the diagonal bevel. To keep the initial operation predictable, require twice the setback to be strictly smaller than both transverse dimensions of each selected edge. This conservative rule prevents opposing cuts closing off a face and applies uniformly even for one edge.
- **Keep the UI small.** Show a contextual numeric distance field with Apply/Return and Cancel/Escape, keeping the camera and selection in place. No live draft mesh is required. Commit the operation as one source edit; reuse the History expression editor for its distance and list the referenced edges on the step.

## Risks / Trade-offs

- Projected silhouette and shared vertices can be ambiguous → use depth comparison, deterministic tie-breaking, and tests at oblique angles and after camera pan.
- Tessellation can split an edge → map visible segments to canonical box face pairs, deduplicate selection by pair, and never persist triangle IDs or endpoint coordinates.
- A source edit can make a distance too large or remove the box-shaped input → report the affected step rather than retargeting the edge; keep the last good preview on global render failure and leave independent current geometry available when supported by the existing step-diagnostic path.
