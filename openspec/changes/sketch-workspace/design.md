## Context

The visual-model rail currently exposes rectangle and Line actions conditionally. Rectangle placement can temporarily switch to a top-down preview, while Line placement already uses the projection, evaluated sketch topology, and source-linked snaps. The parser supports XY and offset XY sketches. Existing sketch-region picking and Extrude already provide the handoff to solids.

## Goals / Non-Goals

**Goals:** Make XY sketching an explicit workspace; draw and edit several shapes in one sketch; author an exact Center Rectangle and extrude it without opening Code.

**Non-goals:** XZ/YZ, Space-to-face, attached or arbitrary planes, Diagonal and 3 Points Rectangle, visual Slot placement, extension guides, a constraint solver, and changes to ordinary `.scad`. Full Modeling hover-hint parity from the interaction guide is also separate; keep the existing region-selection behavior here.

## Decisions

- **Keep session state separate from source.** Use Modeling, choosing a plane, and Sketching states, with an active plane, optional sketch binding, armed tool, and optional draft. In Modeling, Sketch opens an explicitly selected existing sketch; otherwise it starts a new sketch. An exact XY-facing view can enter directly; an oblique view presents a selectable XY tile and a labeled keyboard-accessible equivalent. Reopening an explicitly selected offset sketch uses its stored plane. Do not select or reuse another sketch just because it is coplanar.
- **Align on entry and keep the view on exit.** After a plane is confirmed, face it orthographically. On exit, leave the same camera pose and framing; the fill and toolbar change, not the view. Plane selection and camera changes never create empty declarations. Initial rectangle-drawing and Line entry points should go through the same session rather than leaving a second sketching mode.
- **Reuse the existing source and edit paths.** Extend the keyed sketch drawing edit used by Line to also append rectangles. A newly drawn sketch and its first drawing are inserted together before `view(...)` as one undoable edit. Subsequent drawings update the same sketch one edit at a time. Use the existing rectangle anchor and dimensions in source: convert the UI center to the existing corner anchor rather than adding alternate syntax. Leave user-authored parameters and metadata intact.
- **Keep tool behavior explicit.** **L** arms Line; **R** arms Center Rectangle; focusable text inputs keep normal typing. Show a white active button, a dim `Center` label under Rectangle, a white drawing crosshair, and one non-interactive top-center hint that advances with the draft. For a rectangle, pick the center, preview width and height from the pointer, and commit with an extent click or Return. Once a center exists, Tab moves between positive finite width and height fields for exact entry. Each committed Line segment starts the next draft with a reference to its end. Escape clears that draft or chain and leaves Line armed; another Escape exits. The explicit Exit button discards an unfinished gesture and exits, retaining finished drawings.
- **Separate editing visibility from selection.** Suppress the active sketch's closed-region fill while editing; show blue finished curves and orange draft geometry. Restrict snap dots to the active sketch in Sketch mode. Add a green local-origin site even before the first sketch declaration exists and give it priority when it coincides with another site. Retain the existing Snap toggle and geometry-linked Line behavior; Snap off disables both markers and snapping. After exit, restore filled-region selection and contextual Extrude, with no snap dots. Solids initially contains Box, which keeps its current explicit base placement; other solid actions remain contextual.

## Risks / Trade-offs

- Mode switches could create empty sketches or fragmented undo → keep all drafts transient and test Undo immediately after the first commit.
- Camera and picking could disagree after flattening → share the existing projection and test origin and endpoint picks on both default and offset XY planes.
- Keyboard tools could steal typed letters → scope L/R to Sketching with viewport focus. Verify ordinary input and existing modeling commands remain usable.
- A single slice could grow into generalized CAD → expose only the supported plane and tools; keep new plane references and rectangle variants in follow-up changes.
