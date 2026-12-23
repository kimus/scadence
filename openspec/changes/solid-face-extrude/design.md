## Context

`crates/app/src/modeling/solid_selection.rs` stores planar face selections as transient patch references. `crates/openscad/src/model/split.rs` already interprets six named box faces; it currently accepts names such as `"top"` and resolves location from the box dimensions. Current Extrude in `model.rs` resolves a sketch or sketch face. The shared viewport draft in `crates/app/src/modeling/extrude.rs` previews a candidate source snapshot and assumes a new body and a fixed Z normal.

## Goals / Non-Goals

**Goals:** Use one selected full box face as an Extrude input, preserve named linkage through edits, and reuse the native draft with Add to Body and New Body choices.

**Non-Goals:** Stable identifiers for arbitrary or curved solid faces, edge selection and Chamfer, inward cuts, multiple selected faces, general push/pull or offset-face editing, and changes to the existing face-selector spelling or sketch result default. Do not change the original SKÅDIS source.

## Decisions

- **Resolve a supported face geometrically, then save its name.** Compare the picked connected patch against the evaluated box face plane, orientation, and full extent in the current revision. Offer Extrude only for exactly one valid match on a current eligible body. Share the existing box face names and direction mapping with Split. Do not infer a face name from a triangle index or from a normal alone.
- **Use the familiar face input and context-specific result default.** For example, `const taller = extrude(box1.face("top"), { distance: 4 });` performs Add to Body. For a separate body use `result: { mode: "new" }` on the same form. The parser distinguishes a box face name from the path-based sketch face form. Omit an explicit default when generating source; other operations and existing scripts keep their semantics. A source reference to a consumed or unsupported box binding is invalid.
- **Represent full-face extension as box extents.** An outward Add to Body on a full axis-aligned box face is an enlarged box: increase the dimension on that axis, and shift the minimum corner outward for a negative-axis face. Consume the prior binding and inherit its stable item ID and display metadata. New Body emits only the adjoining slab with a fresh ID and does not consume the input. Both are still rectangular boxes, so the same face resolver can derive their six named faces if used by subsequent Extrudes. Evaluate dimensions and positions from source expressions on rebuild, not from saved world coordinates. Track the input in dependency and deletion checks and include new extents when deriving split bounds.
- **Share the draft, not the sketch assumptions.** The draft carries a face origin, normal, mode, and expected result ID. Project the actual axis to determine arrow direction and drag distance; keep numeric input available when the projected axis is too short. Add to Body displays the draft in place of its original visible target rather than overlaying two coincident bodies. New Body previews alongside the committed input. A mode switch revises the transient snapshot; cancellation or a late render must not change the committed mesh, Code, or History.
- **Keep history source-backed.** One confirmed operation is one undoable statement before `view(...)`. The source expression remains editable in History. Show the mode alongside the distance in the viewport, including the default, so the user knows which body outcome will be committed.

## Risks / Trade-offs

- A transient patch can look parallel to a box face without being the full face → require a unique match to the eligible rectangular footprint and reject stale preview revisions.
- A draft that retains the target ID can be confused with the committed mesh → key draft publication by revision and result ID, and hide the original only while a valid replacement draft is shown.
- A full-face extension is not a general face-editing algorithm → keep box extents explicit and test positive and negative faces; do not extend the implementation to arbitrary geometry through heuristic face references.
