## 1. Named solid-face extrusion

- [x] 1.1 Share the six existing box-face names and direction mapping. Parse source-backed `extrude(body.face("top"), options)` separately from sketch face inputs and reject unsupported or consumed inputs.
- [x] 1.2 Lower outward extension from parameterized box extents for both result modes. Preserve the target ID and metadata in Add to Body, allocate a new independent ID in New Body, and track dependency, deletion, and Split bounds.
- [x] 1.3 Reuse the source profile for connected top and bottom caps, preserving holes, offset planes, and editable dimensions. Reject ambiguous disconnected caps.
- [x] 1.4 Test positive and negative faces, mode defaults and errors, source-driven resize or move, distinct outputs, and the unchanged sketch and Split paths.

## 2. Viewport tools

- [x] 2.1 Offer Extrude for one selected solid face. Match current full box faces or connected caps to their source names when clicked; show a top-center hint instead of a draft for other faces.
- [x] 2.2 Reuse the interactive draft with the selected face normal and signed distance for supported solids. Pull outward or push inward in one undoable edit; a push keeps the selected body ID and rejects collapse. Keep positive-only sketch and New Body behavior.

## 3. Verification

- [x] 3.1 Script box-face and cap selection, outward preview, cancellation, both result modes, resize and reopen, and preservation of IDs, names, and visibility. Verify mixed selections do not offer Extrude and unsupported single faces explain the limit on click.
- [x] 3.2 Run `just check`, the solid-face Extrude UI checks, and existing solid-selection, viewport-action, sketch-face, and visual-modeling suites.
- [x] 3.3 Test linked straight-wall push/pull on convex sketch extrusions, including diagonal picking, repeated moves, parameter changes, and rejection beyond collapse.
