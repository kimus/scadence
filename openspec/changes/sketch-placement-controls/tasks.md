## 1. Sketch toolbar and grid

- [x] 1.1 Add dim L, R, and Esc keycap badges. Preserve accessible labels, the white active-tool icon button, Center subtitle, and viewport-only drawing shortcuts.
- [x] 1.2 Share an adaptive, sketch-local minor grid step between rendering and snapping. Show the effective millimeter step and a default-on per-tab Grid Snap toggle independent of the geometry magnet.

## 2. Placement

- [x] 2.1 Use one pointer candidate for preview and commit, with compatible geometry snaps ahead of the grid and free placement last. Keep geometry-linked Line endpoints, and save grid picks as literal coordinates.
- [x] 2.2 Apply Shift live for horizontal/vertical Line and square Center Rectangle placement, including press/release without pointer movement and off-grid anchors. Leave typed dimensions exact and keep camera and committed geometry unchanged.

## 3. Verification

- [x] 3.1 Test adaptive step changes, agreement with the rendered grid on XY and offset XY, independent toggles, linked geometry priority, Shift preview/commit, and exact entry while grid snapping is enabled. Update the Sketch workspace documentation and affected scripted fixtures.
- [x] 3.2 Run `just check`, the new placement controls checks, and the sketch workspace, snap dots, sketch faces, and viewport-action regressions.
