## Context

`crates/app` already provides native tabs, a source editor, Customize, preview overlays, and a revision-gated worker in `render.rs`. `crates/openscad` provides bounded in-process evaluation and dependency tracking. `preview.rs` currently uploads a combined mesh and derives its center and scale from mesh bounds; this is suitable for the existing SCAD editor but would make a visual-model dimension change implicitly refit the camera. The spike needs a separate document kind and a small source language layer, not a second modeler or geometry engine.

## Goals / Non-Goals

**Goals:** Prove viewport authoring of an XY rectangle, expression-driven extrusion, one named body, distinct Items and History views, and reliable source/save/reopen behavior. Preserve camera framing and item identity across edits.

**Non-Goals:** A general SCAD importer or feature editor, a public OpenSCAD export UI, advanced sketches, full constraint solving, face/edge picking, extra body operations, suppression, rollback, and grouping History by body.

## Decisions

1. **Keep one authoritative `.scadx` text buffer.** Add a document kind dispatched through the existing tab/file flows. Model tools edit the same buffer as Code, through ordinary undoable edits. Use `sketch stable_id() { … }` and `feature stable_id() { … }` with ordinary SCAD bodies; use a narrowly scoped, versioned metadata comment for display names and the extrusion's stable body ID. Keep identifiers distinct from user-facing names. An explicit top-level feature call publishes the body; merely declaring a sketch does not create a solid. This avoids sidecar synchronization and does not ask a stock OpenSCAD parser to accept native `.scadx`.
2. **Parse only the extension and the editable shapes.** Use token-aware recognition with byte spans for declarations and the supported anchored rectangle and linear-extrusion forms; validate references before evaluating. Lower declaration keywords to `module`, retaining line mapping for diagnostics. Visual field changes replace only the captured expression span; do not rebuild unrelated source or infer a new sketch after a bad edit. Keep valid but unsupported bodies out of the visual field editor rather than claiming round-trip editing for arbitrary SCAD code. Ordinary SCAD lowering for the tested subset is a seam for future export, not a new File action.
3. **Let OpenRSCAD evaluate parameter expressions.** Store SCAD expression text in dimensions and height, and edit persistent top-level assignments in the model buffer through Code. Never bake an evaluated literal into `height / 2` or reuse the existing preview-only Customize override state to save parameter edits. Use the existing tracked worker and revision checks for model geometry; get the sketch outline from evaluation of the lowered sketch as 2D (OpenRSCAD's `render2d`), not a duplicate expression evaluator. Keep the last valid result on invalid edits.
4. **Separate Items from History.** Build a viewport-first model workspace with a left Items panel grouped into Sketches and Bodies and a chronological drawer in the right preview toolbar. Reuse Rune's input and existing overlay patterns. Use origin XY placement with a fixed first corner and independent width/depth; an orthographic sketch view can map pointers to XY without requiring arbitrary-face picking. Code and Items are two views of the same tab, not separate documents. Store selection and view visibility separately from geometry; hiding the single body skips its draw rather than suppressing evaluation, changing output, or clearing camera framing.
5. **Keep visual-model camera framing stable.** Retain the framing origin and scale across edits, in addition to the existing per-tab orbit and zoom. Use an initial fit when geometry first becomes available and recalculate only for an explicit Fit Model action after that. Leave the existing `.scad` compositor behavior unchanged. The single-body spike can select in Items and does not require per-face IDs or multiple body meshes.

## Risks / Trade-offs

- **Text and visual fields can drift** → Record source spans for the current revision, reparse before applying a stale visual action, and test that comments, formulas, and names survive round trips.
- **Drawing and model coordinates can diverge** → Test the XY projection and fixed anchor against mesh bounds, not just against a screenshot.
- **OpenRSCAD errors can be model-level** → Keep source line diagnostics and stale framing; do not guess which feature caused an engine-wide error.
- **A richer dialect could expand quickly** → Limit visual recognition and test fixtures to one rectangle and one extrusion; defer generic syntax extensions and metadata beyond what this workflow uses.

## Migration Plan

The change is additive. `.scad` and plain-text files are neither migrated nor rewritten. Give the experimental source format a version and report unsupported versions rather than rewriting them. Model documents remain ordinary editable text if opened outside the visual workflow.

## Open Questions

No blocking product decisions remain for the spike. Use one fixture to validate that bounded evaluation and 2D contours align with the ordinary SCAD solid; broader syntax compatibility and export UX are follow-up decisions.
