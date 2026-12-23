## 1. Visual model source and engine

- [x] 1.1 Add a versioned `.scadx` reader for the rectangle/extrusion subset, with stable sketch, feature and body IDs, display names, explicit output, source spans, and reference diagnostics. Test that comments and strings are not mistaken for declarations.
- [x] 1.2 Implement lossless field and name edits to supported source spans, retaining formula text and unrelated source, and lower supported declarations to ordinary SCAD with source-line diagnostics. Test the `.scadx` round trip and compare lowerer output against equivalent plain SCAD geometry.
- [x] 1.3 Plug the lowered model and evaluated XY outline into the bounded OpenRSCAD render pipeline; ensure results for stale revisions cannot replace newer ones and errors keep the last good preview.

## 2. Visual model workspace

- [x] 2.1 Add **New Model**, `.scadx` open/save/reopen, and a viewport-first model tab with a Code view sharing the same undoable buffer. Cover normal `.scad` and plain-text tab behavior with regression checks.
- [x] 2.2 Draw a rectangle on XY from a fixed corner, then create a single extrusion with a literal or expression-based height. Keep the viewport camera and framing fixed through source and dimension edits; make Fit Model reframe explicitly.
- [x] 2.3 Add left Items groups for Sketches and Bodies with selection, rename and hide/show; keep visibility separate from evaluation. Add the right History drawer and editable rectangle/extrusion fields; keep persistent variable edits in the source and expose rebuild errors without rewriting invalid content.

## 3. End-to-end verification

- [x] 3.1 Add a sample `.scadx` model and document how to open Code, Items and History. Exercise drawing a 20 × 30 rectangle, extruding with `height / 2`, renaming/hiding the body, changing width to 40 and `height` from 20 to 30, and reopening with the same body ID, label and formula and a 40 × 30 × 15 solid at the same anchor.
- [x] 3.2 Verify invalid-edit recovery and camera/visibility behavior in a scripted UI test or repeatable native check; run `just check` and capture the visual workspace with `just snap` or an equivalent scripted snapshot.
