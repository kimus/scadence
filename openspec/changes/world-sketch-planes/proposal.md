## Why

The Sketch workspace only authors XY sketches. A model that needs a side profile must be reoriented or built another way, even though the basic drawing and Extrude workflow already exists. World XZ and YZ should be as direct to use as XY.

## What Changes

- Offer **XY**, **XZ**, and **YZ** as unlabeled, borderless squares aligned to their world planes. Hover or keyboard-focus a square to brighten it and preview its grid without moving the camera. Click or press Enter to choose it.
- If the camera is exactly face-on to a world plane, enter that plane directly; an explicitly selected existing sketch still takes precedence. Enter Sketch mode looking squarely at the selected plane and use its local axes for drawing, grid, snaps, and Shift constraints.
- Save the plane orientation in `.scadence` only when the first drawing is committed. Preserve existing default and offset XY syntax and allow stable source references on all three world orientations.
- Select closed regions on any supported plane and extrude perpendicular to that plane with the existing draft, editable distance, and confirmation flow.

## Capabilities

### New Capabilities

- `world-sketch-planes`: Choose, edit, and extrude sketches on the three orthogonal world planes.

### Modified Capabilities

None. This extends the completed but unsynced `sketch-workspace` and `sketch-placement-controls` changes.

## Impact

Touches `.scadence` plane parsing and lowering, the native Sketch picker, camera projection and grid, snapping and region picking, and sketch-based Extrude. Ordinary `.scad` and existing XY models are unchanged. Sketching on solid faces, persistent face attachment, arbitrary planes, new solid-cap references, and snapping the Extrude drag distance are separate work.
