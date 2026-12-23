## Why

Scadence can edit highlighted SCAD but cannot yet show whether an edit changes the model. A saved-file workflow proves the official OpenSCAD process and Rune mesh viewport before introducing unsaved buffers or automatic renders.

## What Changes

- Open one existing `.scad` file, edit it in the current editor, save it in place, and explicitly request a render.
- Run a separately installed official OpenSCAD CLI in the background and display its binary STL in a Rune GPU viewport with orbit, zoom, and fit.
- Show compile failures and keep the last successful mesh of the same document, marked stale when it no longer represents the current file.
- Validate a temporary copy of the user's SKÅDIS parametric model and a separate relative-include fixture. Do not add the user model to the repository.
- Defer live rendering, unsaved-source rendering, tabs, Customizer, export, and editor chrome cleanup.

## Capabilities

### New Capabilities

- `saved-file-preview`: Open, edit, save, and manually render one SCAD file into an interactive preview.

### Modified Capabilities

## Impact

Extends the app's single-document state, the existing OpenSCAD subprocess wrapper, and the viewport mesh crate. The first acceptance target is macOS with a runnable external OpenSCAD CLI.
