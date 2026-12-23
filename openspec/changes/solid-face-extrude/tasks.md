## 1. Named box-face extrusion

- [x] 1.1 Share the six existing box-face names and direction mapping. Parse source-backed `extrude(body.face("top"), options)` separately from sketch face inputs and reject unsupported or consumed inputs.
- [x] 1.2 Lower outward extension from parameterized box extents for both result modes. Preserve the target ID and metadata in Add to Body, allocate a new independent ID in New Body, and track dependency, deletion, and Split bounds.
- [x] 1.3 Test positive and negative faces, mode defaults and errors, box resize or move, distinct outputs, and the unchanged sketch and Split paths.

## 2. Viewport tools

- [x] 2.1 Match an exclusive, current planar selection to an eligible named box face and offer Extrude only for that selection.
- [x] 2.2 Reuse the interactive draft with the selected face normal and an Add to Body / New Body control. Preview replacement or independent addition as appropriate, and commit one undoable source statement with defaults omitted.

## 3. Verification

- [x] 3.1 Script side-face selection, outward preview, cancel, both result modes, resize and reopen, and preservation of IDs, names, and visibility. Verify mixed and unsupported selections do not incorrectly offer the operation.
- [x] 3.2 Run `just check`, the solid-face Extrude UI checks, and existing solid-selection, viewport-action, sketch-face, and visual-modeling suites.
