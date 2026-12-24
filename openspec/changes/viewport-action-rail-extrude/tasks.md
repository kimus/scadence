## 1. Camera and action rail

- [x] 1.1 Preserve orientation, zoom, and framing when selecting or reselecting sketch faces. Use consistent hit-testing and highlighting from the current view, handle edge-on views, and distinguish clicks from orbit gestures.
- [x] 1.2 Move existing modeling commands into a native contextual action rail with visible or discoverable labels, a face deselection action, and persistent Items and Code entry points. Retain the existing body operation behavior.

## 2. Interactive Extrude

- [x] 2.1 Route single-profile and explicit-face Extrude into a shared draft. Display the selected footprint, projected normal arrow, editable millimeter value, and confirmation/cancel controls, including when the normal is not draggable in the current view.
- [x] 2.2 Preview the draft from a transient source snapshot using OpenRSCAD; coalesce updates and reject late results on revision changes, cancellation, or tab changes.
- [x] 2.3 Validate the distance and commit exactly one undoable source edit, without changing History or the saved source during preview. Verify Enter and Tab confirm, Escape restores the committed preview, and outside clicks, orbit, and pan leave the draft open.

## 3. Explicit placement

- [x] 3.1 Arm Add Box without editing source. Preview the existing default box at the hovered base corner on the active sketch plane or world XY, and commit it on a valid click without moving the camera.
- [x] 3.2 Use two viewport picks for Draw Line, with first-point and segment previews, existing snap references, and a single source edit on the second valid click.
- [x] 3.3 Share placement hit-testing and cancellation behavior; test Escape after the first Line point, edge-on planes, and orbit without placement.

## 4. Verification

- [x] 4.1 Script action rail transitions, orbit and oblique face picking, arrow and numeric distance changes, confirmation, and cancellation without a History or source edit. Check that the selected face references and accepted distance survive save/reopen.
- [x] 4.2 Script Box and Line placement, checking the chosen coordinates, camera preservation, no intermediate edits, and cancellation without a new History step.
- [x] 4.3 Adapt the existing sketch-face and visual-modeling suites to confirm Extrude and place Boxes and Lines explicitly, retain their prior assertions, and run both suites and `just check`.
