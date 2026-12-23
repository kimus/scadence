## Why

The SKÅDIS-style pegboard already rebuilds when its numeric inputs change, but users must open Code to change them. A Parameters panel is the next step toward a viewport-first workflow: users can resize an existing model without learning its script or editing construction details in History.

## What Changes

- Add an explicit numeric `parameter(defaultValue, options)` declaration to Scadence Script. Plain constants and derived expressions remain private to Code.
- Add a Parameters drawer for `.scadence` models with exposed parameters. Each row pairs a label and optional description with an editable value and bounded step buttons when applicable. Commits edit the source value, mark the document dirty, rebuild the model, and support Undo and Save.
- Expose **Slots per row** and **Row pairs** on the existing pegboard example. Keep the existing sketch and pattern workflow unchanged in this change.

## Capabilities

### New Capabilities

- `scadence-parameters`: Explicit numeric model inputs and a source-backed, undoable Parameters drawer for visual-model documents.

### Modified Capabilities

None.

## Impact

Touches the Scadence parser/lowering, native model toolbar and drawer, and pegboard example and checks. Ordinary `.scad` Customize remains a preview override and is not changed. Selecting individual drawings from a shared sketch for extrusion is a separate follow-up; this proposal neither changes Extrude nor migrates the original `.scad`.
