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

## Render a Studio image

Open a native `.scadence` model and select **Studio** (the camera icon) in
the viewport toolbar. Drag the shaded preview to orbit, right- or
middle-drag to pan, and scroll to zoom. Pan and zoom are saved with the Studio
shot and used in the final render. Use **Fit Shot** in the toolbar to reset
pan and zoom without changing the camera angle. Select **Modeling** to return
without moving the Modeling camera. The collapsible left panel switches
between **Items** and **Project** in either workspace.

In Studio, click a solid in the viewport or select it in **Items** to edit
its finish. Use the eye in **Items** to change its Studio visibility without
affecting Modeling. Open the right inspector to choose a finish in
**Materials**, then adjust color, roughness, or transparency. Only Printed
Plastic adds world-Z print layers. **Lighting** offers Dark, Neutral, and
Bright light boxes, with independent tint, brightness, and direction. The
shadow-catching floor does not become part of the model. Transparency lets
light through a solid, not through the image background.

Select **Resolution** (720p, 1080p by default, 1440p, or 4K), then choose
**Render**. Studio shows progress and lets you cancel. Only the final render
resolves print layers, transparency, and soft shadows. It uses the same shot
settings at the requested size or reports an error. **Copy Image**
puts image data on the clipboard; **Save PNG…** saves the same result without
rerendering. Scadence asks before replacing an existing PNG.

Studio requires the default SolidCraft build. Final rendering also requires
a GPU accepted by the product renderer (Metal on macOS, Vulkan on Linux, or
D3D12 with DXC on Windows). Unsupported devices or models produce a render
error; the real-time preview is never substituted for the final image. Embedded meshes are not supported in Studio, and
transmission needs closed, nonintersecting optical solids. Studio does not
open `.sc` or `.scad` files.

Save the `.scadence` document normally to keep the Studio shot. A saved file
reopens in Modeling; switch to Studio to resume. In the native `view()` block,
`studio` stores camera, lighting, resolution, and visibility overrides
(`hiddenItems` and `shownItems`). `items.<id>.material` stores the finish
for a stable solid ID. These fields do not affect geometry or Modeling exports.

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
