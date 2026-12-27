## Why

Scadence can model parts and preview OpenSCAD files, but users need a repeatable way to send finished geometry to slicers or OpenSCAD and bring evaluated OpenSCAD geometry into a native document. Users should be able to make the same conversions from the desktop UI or the command line without changing the source.

## What Changes

- Add `scadence export <input> --output <path>`. Select the conversion from the input and output extensions and report supported pairs for an unsupported conversion.
- Add **File → Export…** for the active document. The save dialog offers STL, 3MF, and OpenSCAD for `.scadence` documents, and Scadence imported geometry for `.scad` documents. The desktop UI and CLI share conversion logic and file-safety rules.
- Export `.scadence` to `.stl` and `.3mf` for printing. Export the visible finished solids, excluding sketches, hidden cutters, and intermediate bodies. Use millimeter coordinates for unitless STL; write explicit millimeter units and preserve separate visible bodies in 3MF.
- Export `.scadence` to `.scad` with equivalent visible finished geometry in stock OpenSCAD. Do not promise that native feature history remains editable in OpenSCAD.
- Convert `.scad` to `.scadence` by resolving includes and imports relative to the source as when opening it normally, then embedding the evaluated geometry in a portable native document. Present the result as imported geometry and tell users that native feature history was not reconstructed.
- Leave inputs untouched, refuse to overwrite existing outputs by default, and leave no partial output if a conversion fails.
- Use `examples/pegboard-finished.scadence` to verify dimensions and all 50 openings across STL, 3MF, and stock OpenSCAD. Convert the generated `.scad` back to `.scadence` and verify shape preservation and portability without the original source or sidecar files.
- Keep STEP and lossless feature-history round-tripping out of scope. This change is separate from the history movie export.

## Capabilities

### New Capabilities

- `model-format-export`: Desktop and CLI export from native Scadence documents to STL, 3MF, and stock OpenSCAD, with safe output handling.
- `openscad-geometry-import`: Desktop and CLI conversion from OpenSCAD to a self-contained Scadence document containing imported geometry rather than reconstructed feature history.

### Modified Capabilities

None.

## Impact

- Scadence CLI dispatch and the desktop File menu and save dialog, plus shared finished-solid evaluation, visibility, and format writers. The native document format and viewport gain support for embedded imported bodies.
- CLI and desktop documentation, coverage for both entry points, and format-level regression tests, including a stock OpenSCAD compatibility check for the finished pegboard.
