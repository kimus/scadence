## Why

Temporary guides help place new points but can't fix a line that overshoots or stops short of a boundary. Trim and Extend let users close a sketch profile without redrawing its lines.

## What Changes

- Add **Trim** (`T`) and **Extend** to the Sketch toolbar. Hover previews the precise edit; a click applies one undoable source change.
- Edit standalone straight profile lines. Other real profile edges in the active sketch, including rectangle and slot boundaries, can stop a cut or extension. Temporary guides and construction lines are not boundaries.
- Trim removes the clicked portion up to the nearest crossings; Extend continues the chosen endpoint to the first forward crossing. Refuse ambiguous edits or edits that would silently retarget an existing reference.
- Verify a profile with one undershot and one overshot corner can be cleaned up and extruded without opening Code.

## Capabilities

### New Capabilities

- `sketch-trim-extend`: Preview and edit standalone lines against finite sketch boundaries.

### Modified Capabilities

None. No existing durable capability spec is being replaced.

## Impact

Sketch workspace, in-process intersection queries, source edits, native regressions, and sketch documentation. No new document schema or dependency.
