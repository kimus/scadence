## Why

Scadence can edit and preview OpenSCAD code but cannot yet author a model through sketch and feature tools. A small end-to-end prototype will test whether visual edits, editable source, and history can share one document while reusing the existing OpenRSCAD engine.

## What Changes

- Add **New Model** for viewport-first `.scadx` documents, with source available on demand. **New File** and existing `.scad` and text tabs keep their current behavior.
- Draw one rectangle on the XY plane, edit its dimensions without moving its anchor, and extrude it into one named body. Dimensions and extrusion height can reference saved variables and OpenSCAD expressions such as `height / 2`.
- Show separate **Sketches** and **Bodies** groups in Items on the left, with selection, rename, and hide/show. Show chronological sketch and extrusion steps in a History drawer opened from the preview toolbar on the right.
- Save and reopen a single `.scadx` source file with editable steps, formulas, and stable item identities. Translate supported declarations into ordinary OpenSCAD and verify equivalent geometry; a public export action is not part of this spike.
- Defer Add Box, multiple bodies, cuts, splits, patterns, suppression, rollback/insertion, By Body history, sketch constraints, and face picking.

## Capabilities

### New Capabilities

- `visual-modeling`: A one-sketch, one-extrusion visual workflow with editable history and source, persistent parameters, and a named body.

### Modified Capabilities

None.

## Impact

- Scadence app: document kinds and native File actions, model workspace, Items and History, sketch interaction, and per-tab preview state.
- Language and OpenRSCAD adapter: narrowly scoped `.scadx` declarations, source edits/lowering, diagnostics, and rendering through the existing in-process engine.
- Tests and docs: repeatable round-trip, geometry, and UI checks plus a small example model. No second geometry engine, helper process, or separate project format.
