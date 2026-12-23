## 1. Scadence Script inputs

- [x] 1.1 Parse explicit numeric parameters, preserve their literal spans and labels, and lower values through the existing numeric binding path without adding History steps.
- [x] 1.2 Share validation for defaults and edits, covering finite values, optional bounds and increments, and rejection of invalid options. Test that derived constants stay private and still evaluate normally.

## 2. Source-backed Parameters drawer

- [x] 2.1 Add the visual-model toolbar action and per-tab drawer with labeled numeric fields in source order. Keep the existing `.scad` Customize path unchanged.
- [x] 2.2 Commit valid changes as one undoable edit to the current literal; handle invalid values, Escape, stale drafts, and no-op edits without changing source. Verify Undo/Redo and rebuilds with Code closed.

## 3. Pegboard and verification

- [x] 3.1 Expose Slots per row and Row pairs in the example and document the new workflow. Keep its three sketches and existing geometry unchanged.
- [x] 3.2 Extend the geometry and scripted UI checks to verify the 50-to-60-slot resize, rejected edits, Undo/Redo, and persisted values after reopening. Run `just check` and the scripted visual modeling suite.

## 4. Compact parameter rows

- [x] 4.1 Add optional source descriptions and align the labels and numeric controls in property rows.
- [x] 4.2 Add bounded, undoable step buttons, verify fractional stepping in unit tests, and cover increment, decrement, Undo, and saving in the scripted UI checks.
