## Context

Straight-edge Chamfer already supplies depth-tested edge picking, stable `BoxEdge` references, source insertion before `view`, and a History distance property. Fillet uses the same box extents and edge identities but changes the geometry and calls its input Radius.

## Goals / Non-Goals

**Goals:** Round selected box edges in one operation; round fully selected three-edge corners cleanly; keep the radius editable and selection references stable across compatible resizes.

**Non-goals:** Concave, curved, or arbitrary solid edges; variable-radius fillets; tangent-chain selection; a blend where exactly two of a corner's three edges are selected; finishing the rounded SKÅDIS bezel.

## Decisions

- **Reuse the viewport selection and draft patterns.** Offer Fillet beside Chamfer for an edge-only selection on one supported body. Show a Radius field with Apply/Return and Cancel/Escape; no live draft mesh required. Explain unsupported corner selections without discarding picks or changing the source.
- **Persist named edges and an expression:** `const rounded = fillet(block, { edges: [block.edge("top", "front")], radius: 2 });`. Consume the target and inherit its item ID, name, and visibility. Resolve box extents at rebuild time; the result is no longer a named box. History lists the edges and preserves the editable radius expression. Leave Chamfer syntax and behavior unchanged.
- **Use OpenRSCAD for the evaluated solid.** The ideal surface along an edge is a quarter-cylinder centered one radius inward from each adjacent face; a corner with all three edges selected uses a tangent spherical octant. Divide the box into bands at the radius setbacks to determine which edge or corner rule applies. A corner with one selected edge continues that edge's cylindrical cut; with no selected edges it stays sharp. Match tessellation along the shared cylinder/sphere boundaries and let OpenRSCAD perform the Boolean operations.
- **Bound the first version.** The radius must be positive, finite, and less than half each relevant transverse box dimension. Reject exactly two selected edges incident at any corner: a naive intersection of two cylinders leaves a crease and is not the promised smooth blend.

## Risks / Trade-offs

- Independent meshes can leave seams at cylinder/sphere joins → align sampling and test that the result is closed and that the seam cross sections match.
- Resize or radius edits can invalidate an otherwise stable operation → report the Fillet step issue, block dependent operations, and leave independent current geometry available.
- Partial corner selections are limited → explain which corner needs either one fewer or one more selected edge; never silently change the selection.
