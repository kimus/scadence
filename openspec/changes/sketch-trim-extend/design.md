## Context

`Sketch` retains drawing keys and source spans; `sketch_faces::keyed_edit` is the existing insertion path. `Topology` has the resolved line and arc curves and existing intersection math. Extrude stores keyed face paths; line endpoints elsewhere can refer to an edge at a fraction or to an intersection. Changing the meaning of a retained key is as risky as deleting it.

## Goals / Non-Goals

**Goals:** Clean up overshoots, gaps, and an interior unwanted segment from the sketch viewport. Keep unaffected source intact and make each click one undoable edit.

**Non-goals:** Editing composite boundaries themselves, trimming or extending arcs, crossing a projected edge from a different sketch, using temporary guides or construction geometry as boundaries, auto-repair of existing dependencies, and solver constraint transfer.

## Decisions

- Add two armed Sketch tools. Hover and click share the same candidate resolver and verify that the resolved topology still matches the document revision. Paint removed spans differently from added spans; offer a brief reason when an otherwise pickable line cannot be edited. Hover, camera gestures, and Escape do not change source.
- Query intersections in sketch coordinates against finite real profile curves in the active sketch, including slot arcs. Reuse existing line/arc math; an Extend source is a forward ray, not a finite segment. Skip the selected line, coalesce coincident hits at shared vertices, and ignore collinear overlaps and touches that do not cross. For Trim split at sorted interior crossings, then remove the portion under the cursor. With no interior crossing do not treat Trim as Delete. For Extend choose the closest strictly positive hit in the selected endpoint's outward direction.
- Replace only the endpoint intentionally edited; keep an untouched endpoint's source verbatim. Save new ends as exact local coordinates and document that they do not follow a moved boundary. If a changed end contains a parameter expression or a nontrivial authored link, show that it would be replaced in the preview; literalizing the endpoint is an intentional consequence of clicking, not a whole-drawing rewrite.
- Retain the key on a single surviving span. If there are two survivors, the one containing the original start keeps the key and the other gets a fresh key. Preserve unrelated declarations and metadata. Treat old unkeyed drawings conservatively if necessary: do not normalize or rename unrelated drawings just to make a cut possible.
- Check dependencies before offering a valid commit. Existing endpoint links to an unchanged end may survive; do not silently reuse a normalized interior fraction, move an incoming endpoint link, or make an ambiguous intersection link resolve elsewhere. Conservatively refuse edits to an edge used by a downstream History boundary when preservation cannot be established. Explain which dependency blocked the edit rather than mutating it. Validate the candidate source against the current revision when committing.

## Risks / Trade-offs

- [Packed or tangent crossings] → Use shared tolerances and deterministic deduplication; make an ambiguous edit a no-op with a useful hint.
- [Broken links after a split] → Block uncertain dependency cases first. Keep unchanged link expressions and give the second survivor a fresh, unused key.
- [Near-miss introduced by rounding] → Write round-trip coordinates, not rounded labels, and verify a cleaned profile really extrudes.
