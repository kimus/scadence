## Why

Picking a sketch face currently changes the view to top-down, Extrude immediately writes a fixed 10 mm feature, and Add Box chooses a location the user did not pick. Keep users in their current view and let them choose the geometry, placement, and distance before committing an operation. Make applicable actions easy to find without adding unimplemented tools.

## What Changes

- Preserve the current camera when picking or reselecting a sketch face. Use the existing sketch geometry for viewport hit-testing.
- Replace immediate Extrude with an interactive viewport tool: highlight the selection, show a normal-aligned drag arrow and an editable distance, preview the result, and commit explicitly.
- Make Add Box and Draw Line enter a placement mode. Preview the location under the pointer; click to place the Box base corner, or click the start and end of a Line. Do not write geometry before the required picks.
- Replace the scattered modeling buttons with a compact native action rail: icons with readable labels or tooltips, grouped by the current sketch, face, or body selection. Keep the existing Items and Code entry points.
- Keep draft changes out of the source and History until commit; Cancel restores the committed view of the model.

## Capabilities

### New Capabilities

- `viewport-action-rail-extrude`: Selection-aware modeling actions, camera-preserving sketch face picking, explicit Box and Line placement, and source-backed interactive Extrude.

### Modified Capabilities

None published. This builds on the completed `sketch-face-extrusion` change without rewriting that change's artifacts.

## Impact

Touches the native viewport input, modeling action rail, Extrude overlay, and preview scheduling and tests. Existing `.scadence` statements and open/rebuild semantics remain unchanged. No arbitrary solid-face picking or placement on arbitrary solid faces, new modeling operations, action search, or Parameters changes are included.
