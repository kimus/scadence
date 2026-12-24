## Context

The model parser reads sketch drawings with stable keys and expression spans. Lines can link to edges, centers, and intersections; rectangles and slots expand into topology used by sketch picking and Extrude. Those links are directional constructions, not equations solved together. Retain the existing path for sketches without constraints.

## Goals / Non-Goals

**Goals:** Solve a bounded two-dimensional sketch deterministically on any supported world plane. Keep persisted geometry, constraint IDs, expressions, and model history in one editable file. Expose useful status without requiring full constraint before extruding.

**Non-Goals:** A general 3D solver, constraint inference from snaps, automatic conversion of existing links, unconstrained curve dragging in the first version, general curves, or broader solid-kernel changes.

## Decisions

1. **Keep source authoritative.** Add an optional constraints collection with stable IDs and typed drawing/subelement references; do not address tessellation edges or drawing array indexes. Initial supported operands are explicit free line endpoints, circle centers/radii, and center-defined circular arcs. Existing linked endpoints, rectangles, and slots remain usable as before; do not silently make them solver variables. An explicitly linked endpoint may be used as fixed reference geometry only if its inputs resolve without depending on the solve; otherwise reject the reference in this first version. Expression-driven seed coordinates remain initial values, not hidden driving constraints.
2. **Solve before topology.** Evaluate model parameters, solve in sketch-local coordinates, validate coincident endpoints and nondegenerate radii and curves, then build keyed boundaries for preview, picking, and Extrude. Preserve those keys through valid numeric edits. A fresh open uses persisted seeds, not the last mesh. Select a deterministic solution nearest the seeds for remaining freedom within tolerance; reject unsupported or ambiguous cases rather than switching branches silently. Preserve arc direction and selected tangent side.
3. **Use a narrow solver interface.** Inputs are seed geometry, relation IDs and evaluated dimensions; outputs are solved geometry, remaining degrees of freedom, and diagnostics with related IDs. Before choosing a dependency, run the bracket, redundant/conflicting fixtures, and a tangent arc on Apple silicon. Check determinism, latency, license/redistribution, and maintenance. Prefer an in-process dependency if it satisfies the tests; do not introduce a process or cloud requirement without reviewing the scope. Finding no suitable solver is a decision point, not permission to promise the full set.
4. **Distinguish drafts from invalid saved source.** Sketch commands preview the solve and commit one undoable edit only when valid. Compatible redundancy may be saved and reported; unsatisfied constraints may not. Code edits remain editable even when invalid. Preserve the last good viewport marked stale and block dependent features rather than feeding them old geometry. Unrelated features follow existing partial-rebuild behavior.
5. **Use existing Sketch and parameter conventions.** Offer only relations supported by the current selection. Highlight linked geometry from a constraint row; expose editable driving values in Sketch with expressions preserved. Global parameters referenced by those dimensions remain editable in Parameters. Include textual status and reasons, not just color.

## Risks / Trade-offs

- Rank and residual tolerances must distinguish true conflicts from redundant or nearly degenerate geometry. Test at more than one practical scale and never report a failed iteration as solved.
- A round hole or arc adds curved sketch topology; use persistent circle/arc identities rather than tying downstream references to segment count.
- A valid solve can still produce an open or self-intersecting region. Report topology errors separately; solving does not guarantee extrudability.
- Preview results must follow existing tab/revision gating, including cancellation or discarding superseded results during parameter edits.
