## 1. Plane model and Extrude lowering

- [x] 1.1 Parse and carry a shared world-axis plane basis with local/world transforms and an evaluated origin. Preserve default and offset XY behavior; accept XZ and YZ without changing existing region keys or drawing syntax.
- [x] 1.2 Transform sketch-region Extrude from local geometry into world space, including draft direction and anchors. Keep existing box and XY cap operations compatible; do not infer new cap names or rotate Box placement.

## 2. Viewport workflow

- [x] 2.1 Render and hit-test three unlabeled plane squares, with nearest-hit selection, hover/focus brightness and grid preview, keyboard activation, and Escape. Enter directly from a matching axis view or a selected sketch where appropriate.
- [x] 2.2 Use the active plane for camera alignment, grid rendering and adaptive snapping, linked points, Shift constraints, drafts, finished outlines, region fills, and depth-tested picking. Keep existing projection preferences on exit and preserve the camera while choosing a plane.
- [x] 2.3 Write the selected plane and first drawing in one undoable edit; ensure existing non-XY sketches reopen and remain editable with Code closed.

## 3. Verification

- [x] 3.1 Test all three basis orientations and signed extrusion bounds, including an asymmetric profile, a linked resize, an offset vertical plane, and unchanged existing XY models.
- [x] 3.2 Add native flows for hover/focus grid preview without camera movement, picking by click and keyboard, face-on entry, Line/Rectangle and snaps, save/reopen, and selecting and extruding a non-XY region. Update user documentation.
- [x] 3.3 Run `just check`, the new world-plane checks, and existing sketch workspace, placement controls, sketch-face, solid-face Extrude, and visual-modeling regressions.
