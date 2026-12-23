## 1. Validate the integration points

- [x] 1.1 On macOS, verify a runnable official OpenSCAD executable and its binary STL invocation on a simple saved cube. If the installed executable cannot launch, record the prerequisite and ask before installing software.
- [x] 1.2 Draw a hard-coded triangle in the Rune preview pane to validate the GPU integration.

## 2. Connect saved files to OpenSCAD

- [x] 2.1 Open one existing SCAD path in the editor and save changes to it. Verify dirty state, failed saves, and protection against accidentally discarding edits when opening another file.
- [x] 2.2 Resolve the CLI override and discovery path, and run Render off the UI thread against the saved source. Show progress and compiler output, reject superseded results, and exercise a relative include with a controlled fixture.
- [x] 2.3 Decode binary STL into the viewport mesh and test valid, truncated, and empty inputs. Check counts and coordinates before uploading a mesh.

## 3. Complete and verify the preview loop

- [x] 3.1 Display successful meshes with orbit, zoom, and fit. Verify that errors keep the last good mesh for the same document marked stale and that opening a different document clears it.
- [x] 3.2 Use a temporary copy of the user's SKÅDIS parametric model and any required relative dependencies. Render, edit one geometry-affecting dimension, save, and render again. Verify changed geometry and then verify the syntax-error path without changing the original. Record the CLI version, checks, and any unverified behavior.
