# Files and preview

[Scadence README](../README.md) · [Modeling guide](modeling.md) · [Development](development.md)

## OpenSCAD compatibility

Scadence also opens, edits, and previews `.scad` files using
[OpenRSCAD](https://github.com/matthova/openrscad) in-process. No separate
OpenSCAD installation or helper executable is required. Opening a `.scad`
file doesn't convert it into viewport modeling steps; those belong to the
native `.scadence` format.

## Open and save files

Scadence starts with no project or file open. Choose **Open Project…** on the
welcome screen to browse a folder, or **Open File…** to open a file directly.
From a terminal, `scadence examples/pegboard-finished.scadence` opens that native
model in the desktop app. Markdown and other UTF-8 text files open in the editor without a 3D preview.
**New File…** and **File → New** (`⌘N`) open a clean `Untitled.scadence` model.
**Save** (`⌘S`) prompts for a name on an untitled buffer;
**Save As…** (`⇧⌘S`) saves to a new path. `*` marks unsaved edits in the tab
and window title. Use **File → Close Tab** (`⌘W`); a dirty tab offers Save,
Discard, or Cancel.

## Export model geometry

Use **File → Export…** and choose a format, or select the format by the output
extension on the command line:

```sh
scadence export examples/pegboard-finished.scadence --output pegboard.stl
scadence export examples/pegboard-finished.scadence --output pegboard.3mf
scadence export examples/pegboard-finished.scadence --output pegboard.scad
scadence export examples/pegboard-finished.scadence --output pegboard.sc
scadence export pegboard.scad --output imported.scadence
```

| Input | Output | Contents |
| --- | --- | --- |
| `.scadence` | `.stl` | Binary STL triangles. Coordinates are in millimeters, but STL does not store units. |
| `.scadence` | `.3mf` | Separately named build objects with explicit millimeter units. |
| `.scadence` | `.scad` | Self-contained geometry for stock OpenSCAD, not editable feature history. |
| `.scadence` | `.sc` | Native SolidCraft design with translated solid features, for opening in SolidCraft.app. |
| `.scad` | `.scadence` | One imported body with embedded geometry; no original source or sidecar files are needed to reopen it. |

Geometry exports include only the visible finished solids, not sketches, hidden
cutters, or bodies consumed by later operations. A SolidCraft design export
keeps the translated timeline and hides tool bodies. It omits the saved-model
cache so SolidCraft.app evaluates the timeline when it opens. The file is not a
round-trip copy of `.scadence`: standalone sketches and source constraints are
not transferred, and embedded meshes are not supported. Desktop export uses the active
buffer, including valid unsaved edits; converting an OpenSCAD tab also uses its
active Customize settings. The CLI uses the settings in the source file.

Conversion runs inside Scadence. It never writes back to the source or publishes
a partial export. The CLI refuses existing destinations; in the desktop app,
confirm before replacing an existing file.

## Export a build movie

Use **File → Export Build Movie…** when the active `.scadence` document has
modeling history. It records the current buffer, including valid unsaved edits,
without saving or changing the document. For a saved file, run:

```sh
scadence animate examples/pegboard-movie.scadence --output pegboard.mp4
```

On macOS, both entry points encode H.264 MP4 with the system's AVFoundation
framework. No FFmpeg or additional encoder install is needed. The movie
replays the actual authored steps in the normal Scadence UI with the Project
panel hidden. Sketches are face-on and framed up close. Lines are drawn one at
a time with endpoint dots, rectangles grow with square corners before showing
any saved corner radius, and slots show the center, direction, width, and length.
The cursor shows clicks on the modeling tools. Solid tools switch to
perspective, and edge treatments highlight complete edges one at a time before
showing the tool click and its saved amount. The recording ends with a fitted
orbit and returns to the default view. The CLI
refuses to overwrite an existing destination; the desktop asks first. An
export failure leaves the destination unchanged.

## Live preview

The preview follows the active tab and updates after a short
pause in typing without saving the source.
Relative includes and imports use the opened file's folder. Saving a dependency
in Scadence refreshes the active model; affected background tabs refresh when
selected. External edits are not watched. Drag to orbit,
scroll to zoom, or use **View → Fit Model** (`⌘0`). The adaptive XY grid and colored XYZ axes mark
the model origin. Hover over the beveled view cube to highlight a face, edge,
or corner, then click to snap to that view. A failed render keeps the previous
mesh visible and marked stale. A valid SCAD file with no geometry shows an
empty viewport instead of an error.

## Customize a SCAD file

Open **Customize** on a SCAD tab to adjust top-level numeric and boolean
parameters. The panel uses OpenSCAD group headings, descriptions and numeric
ranges. Changes apply to the live preview, are kept per tab, and don’t modify
the source file. **Reset** restores the source defaults.

OpenRSCAD implements the OpenSCAD language independently. Some models may
render differently or use unsupported features; see its
[compatibility notes](https://github.com/matthova/openrscad/blob/1a45bd33f2886c32bda32fe6e8358a67ab03f5ef/COMPAT.md).

The earlier `.scadx` format no longer opens as a model; existing
files are left unchanged and can still be opened as text. Ordinary `.scad`
files keep their OpenSCAD workflow.
