## 1. Sketch topology and source references

- [x] 1.1 Model keyed rectangle, slot, and straight-line edges without changing legacy one-profile documents. Resolve drawing dimensions using the existing source expression semantics.
- [x] 1.2 Discover bounded sketch faces and holes using deterministic line/arc junctions. Test a divided slot, an open line, and a rectangle containing two slots.
- [x] 1.3 Parse, serialize, and resolve linked boundary paths. Normalize the union of selected faces, remove shared edges, retain holes, and lower the resolved footprint to OpenRSCAD for Extrude. Test resize, subdivision, canonical round trips, and boundary loss.

## 2. Viewport and recoverable History

- [x] 2.1 Draw a divider in an active sketch, highlight hovered faces, support multi-selection, and author Extrude from selected geometry. Show saved footprints when inspecting an Extrude step.
- [x] 2.2 Return valid current outlines and independent geometry alongside feature-level diagnostics. Mark failed and blocked History steps, identify any last-good bodies as stale, and keep stale results out of dependency evaluation.
- [x] 2.3 Reselect a missing face from the existing Extrude step and commit the replacement as one undoable source edit without adding a History step.

## 3. Verification

- [x] 3.1 Script creation of a full-slot and a half-slot extrusion from a shared sketch. Save and reopen, resize the slot, then remove the divider and verify only the half-slot fails while the current sketch and full-slot remain correct.
- [x] 3.2 Verify results for nested slot faces, dependent-step blocking, and reselection with Undo. Run `just check` and the existing scripted visual-modeling suite.
