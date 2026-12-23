## 1. Source and geometry

- [x] 1.1 Parse Fillet with named box edges and a radius expression; inherit item metadata, reject duplicate/non-target edges and two-edge corner selections, and report invalid radii or blocked steps.
- [x] 1.2 Lower isolated edge rounds and three-edge corner blends through OpenRSCAD. Verify radius, tangency at the corner joins, closed meshes, all orientations, compatible resizing, and dependent-step diagnostics.

## 2. Viewport and History

- [x] 2.1 Offer Fillet beside Chamfer and reuse the numeric draft workflow with a Radius field, clear selection diagnostics, Apply/Return, Cancel/Escape, and one undoable source edit.
- [x] 2.2 Show named edges and an editable Radius in History. Test viewport selection, cancellation, Undo/Redo, resize, and save/reopen without switching cameras.

## 3. Verification

- [x] 3.1 Document the corner rule and radius limits. Run `just check`, the Fillet scripted check, and the Chamfer and viewport selection regressions.
