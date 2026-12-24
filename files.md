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
Markdown and other UTF-8 text files open in the editor without a 3D preview.
**New File…** and **File → New** (`⌘N`) open a clean `Untitled.scadence` model.
**Save** (`⌘S`) prompts for a name on an untitled buffer;
**Save As…** (`⇧⌘S`) saves to a new path. `*` marks unsaved edits in the tab
and window title. Use **File → Close Tab** (`⌘W`); a dirty tab offers Save,
Discard, or Cancel.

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
