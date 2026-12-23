## Context

`crates/openscad/src/model.rs` already records numeric constant spans and lowers them into OpenRSCAD variables. History field commits in `crates/app/src/modeling.rs` edit source text using the document's shared edit buffer. The `.scad` Customize drawer in `crates/app/src/customize.rs` drives preview overrides; it is not a source editor.

## Goals / Non-Goals

**Goals:** Expose author-selected numeric inputs in a native drawer, backed by normal undoable source edits. Make resizing the provided pegboard possible without opening Code.

**Non-Goals:** A separate runtime override system for visual models, visual parameter authoring, booleans or lists, groups, mixed units, and selecting a profile within a shared sketch. The latter is a separate modeling change: one sketch could hold the panel outline and both slot shapes, and each Extrude would explicitly reference its own drawing.

## Decisions

- **Use an explicit declaration.** Parse `parameter(value, { label, description, min, max, step })` only as a top-level constant initializer. Keep the exposed descriptor and the literal span in the model; lower the value through the same numeric variable path as other constants. If the label is absent, use the binding name. Require finite literals for the default and range metadata and validate optional bounds and increments. Use the same numeric validation for Code and panel commits; account for floating-point rounding when comparing fractional step increments.
- **Use a compact property row per number.** Keep controls in source order. Put the label and native text field in two columns with the optional description on its own full-width line underneath. Include minus and plus buttons inside the text field only when a step is declared. Each button commits one increment through the same bounded source edit; disable unavailable steps. Commit with Return or when the field loses focus; reject invalid values in place and let Escape discard the draft. Reuse existing styling and source edit patterns but do not reuse Customize override state. A no-op commit should not produce an undo record or rebuild.
- **Make the source authoritative.** Resolve the current declaration and validate against the current metadata at commit time. If Code, Undo, or a tab change makes a draft stale, discard the draft rather than writing into an outdated span or another model. Keep drawer and draft state per tab. A valid commit goes through the normal document edit, title, preview, and save paths.
- **Expose only pegboard inputs users need.** Declare `holes_x` as Slots per row (1 to 20) and `holes_y` as Row pairs (1 to 15); use integer steps. Leave pitches and derived values as ordinary constants. Do not change the pegboard's sketch layout or geometry from the existing defaults.

## Risks / Trade-offs

- A control could appear to work while silently changing only the preview → assert persisted source edits and undo/redo from the drawer, not merely a different rendered mesh.
- Invalid input or stale spans could corrupt a model → share validation, keep edits local to the literal, and test that rejected or stale commits leave the source untouched.
- The current milestone supports numeric inputs only → use a single numeric field rather than designing generalized forms or metadata for unplanned types.
