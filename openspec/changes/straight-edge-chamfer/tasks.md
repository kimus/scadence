## 1. Stable named edges and Chamfer geometry

- [x] 1.1 Resolve adjacent-face pairs to canonical named box edges, including supported box-face extrusion results. Parse Chamfer, preserve the target item ID, and reject invalid or duplicate references.
- [x] 1.2 Lower the shared equal setback to OpenRSCAD wedge subtraction. Unit-test all edge orientations, adjacent and opposing selections, measured setback and volume, invalid distances, resizing, and metadata on reopen.

## 2. Viewport selection and History

- [x] 2.1 Pick and accent visible supported edges using existing solid depth queries. Implement Shift-toggle, preserve existing body/face/sketch gestures, and gate Chamfer on edge-only same-body selection.
- [x] 2.2 Add the contextual distance control with Apply/Return and Cancel/Escape, single source edit, and no camera changes. Add the editable Chamfer History step and surface step diagnostics.

## 3. Verification

- [x] 3.1 Add a native scripted regression covering oblique and panned picking, occlusion, multi-select, canceled and invalid drafts, History distance edits, Undo, and save/reopen with inherited item metadata.
- [x] 3.2 Document the supported edges and initial setback limit. Run `just check` and the relevant viewport regression suites.
