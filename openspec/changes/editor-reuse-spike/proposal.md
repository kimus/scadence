## Why

Scadence needs an editable native OpenSCAD surface. The OpenCode viewer can be embedded, but the pinned version has no public SCAD highlighting hook. Test whether Rune Kit's native editor meets the same editing and performance requirements without a viewer fork.

## What Changes

- Build a macOS prototype with Rune Kit's native `CodeEditor`, tree-sitter OpenSCAD highlighting, selection, IME composition, and a sample diagnostic.
- Check whether typing, scrolling, and position mapping work on Unicode text and a large real-world `.scad` file.
- Compare the native editor against the recorded OpenCode embed and API findings, then recommend the editor surface to carry forward.
- Defer OpenSCAD execution, 3D preview, project workflow, and LSP integration.

## Capabilities

### New Capabilities

- `editor-reuse-spike`: A runnable editor experiment and the evidence required to choose an editor surface.

### Modified Capabilities

## Impact

Touches the Rune shell and editor/language integration as needed for the prototype. Uses Rune Kit and `tree-sitter-openscad`; does not add a separate rope buffer or an OpenCode fork unless the spike shows a concrete reason and that work is separately scoped.
