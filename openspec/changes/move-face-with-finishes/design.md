## Context

`crates/app/src/modeling/extrude.rs` already provides a paced, revision-gated draft, a shared distance, and multi-face selection. The `SolidExtrude` path and `model/finished_cap.rs` deliberately extend the finished outline or clip the current body; replacing that implementation would change saved models. `model/box_face.rs` and `model/wall.rs` can resize existing box or convex prism geometry, but a prism wall move does not handle a perforated outline or rounded slot. The existing finish evaluators resolve named box edges, straight seams, and slot rims. The in-progress planar-rim work extends that family; it must stay independent of this proposal.

## Goals / Non-Goals

**Goals:** Resize supported finished bodies and slots from flat and rounded handles, replay finishes without changing their amounts, and preserve attachment and History semantics. Use one predictable preview and commit path.

**Non-Goals:** A general-purpose mesh offset, arbitrary B-rep blends, changing source sketch dimensions from the viewport, inventing constraints, underside blind-pocket editing, and guessing Boolean joins with other bodies.

## Decisions

1. **Save a new Move Face operation; keep Extrude Face intact.** A move consumes the current body binding and saves stable logical targets (body extent, named slot/drawing and side/end, or supported rounded extent), a chosen axis where necessary, and an editable signed distance. Keep earlier declarations, expressions, and item identity. A destructive edit of the first Extrude or sketch would rewrite prior design intent. A mesh patch index would not survive tessellation or source edits.
2. **Resolve in the underlying shape's frame, not the triangle normal.** Flat box/cap picks use extents; a finished corner or edge resolves to the owning rectangular extent, and a slot's curved end resolves to the slot length axis. At multi-axis corners let a clear projected drag choose an axis, or let the user choose from an axis affordance; typed input uses the same fixed axis. Canonicalize compatible picks into changes to the minimum and maximum extent on each selected axis. A single pick moves only its own extent; two opposite picks each move by the shared amount in opposite directions. Inner slot handles use the material-facing sign: into the void narrows or shortens it, into the material widens or lengthens it.
3. **Resize the resolved base and replay only supported same-body treatments.** Build a derived shape from the source-backed extents and contours. Start with boxes, rectangular or rounded-rectangular sketches, and keyed stadium slots as an extrusion region or intact through-opening. For an outside move, leave unselected inner paths unchanged. For a slot end move, adjust its center and length from the fixed end; for a straight-wall move adjust its width and tangent semicircles. Use the existing edge, seam, and rim treatment resolvers against the resized topology, in source order using original amount expressions. Do not copy already beveled meshes, substitute another edge, or replay arbitrary downstream Boolean history. If the required provenance or a replay reference is missing, report that rather than guessing. Integrate the generic planar rim work only where it is available and the intended outline remains supported.
4. **Preserve attachment intent explicitly.** `FaceAttachment` currently names an exact box geometry binding. Extend only the supported attachment path to follow the same logical face of a Move Face result, translating its plane without changing the sketch's local geometry. Preserve explicitly historical or unrelated references. Where following an existing attachment requires an update, record it as part of the one Move Face edit, verify declaration order and dependency safety, and refuse an unsafe transfer instead of redirecting a historical dependency.
5. **Use the shared draft pipeline.** Reuse the Extrude interaction for hit testing, typed dimensions, drag snapping and multi-pick feedback without changing its source lowering. Evaluate the moved body and replayed finishes on the draft worker, retain the last valid display while recomputing, and only make the current successful version confirmable. Show the failing boundary or finish. Compare measurable preview and committed geometry, not only the emitted source.

## Risks / Trade-offs

- A rounded render patch can belong to a prior treatment rather than a unique logical extent → Resolve from known source provenance and geometric witnesses; decline ambiguous picks.
- Resizing a slot can put its lip too close to the outside bevel, or a rectangle can become too small for a corner radius → Check the new profile and replay every affected finish; do not shrink radii automatically except where slot width defines its semicircular ends.
- Existing attachments pinned to earlier bindings can introduce a cycle if moved indiscriminately → Follow only the same unambiguous logical face under the declared History rules.
- Replaying finish chains for each drag sample costs more than moving a mesh → Reuse the draft pacing and gate by document and draft revisions; avoid reevaluating unrelated bodies for selection-only changes.

## Migration Plan

Existing files and saved Extrude steps require no conversion. New files containing Move Face need a version that supports its source operation. Validate a repository-owned slotted fixture rather than adding the user's local model to Git.

## Open Questions

No remaining interaction decision blocks the first implementation. Verify which supported treatment provenance paths can be reused as-is and keep unsupported chains ineligible rather than introducing a generalized replay engine.
