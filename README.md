# Scadence

**A fast, native OpenSCAD studio built with Rust and Rune.**

Scadence is an experimental desktop editor for OpenSCAD projects. Its goal is
to combine a native code editor, project workflow and interactive 3D preview
without Electron or a webview.

## Status

Scadence can open, edit, and save multiple `.scad` files in tabs on macOS.
The active tab drives the live preview, which uses
[OpenRSCAD](https://github.com/matthova/openrscad) in-process. No OpenSCAD
installation or helper executable is required.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `scadence` | Rune desktop application and composition root |
| `scadence-editor` | Editable SCAD documents and editor-facing state |
| `scadence-language` | Diagnostics, syntax and future LSP integration |
| `scadence-openscad` | In-process SCAD evaluation and mesh generation |
| `scadence-viewport` | Mesh data and future Rune GPU viewport |
| `scadence-workspace` | Projects, files, tabs and document lifecycle |

See [PLAN.md](PLAN.md) for the implementation handoff, plus
[ARCHITECTURE.md](ARCHITECTURE.md) and [ROADMAP.md](ROADMAP.md).

## Development

Requirements:

- Rustup (the development toolchain is pinned in `rust-toolchain.toml`)
- Git
- CMake and a C++ compiler to build OpenRSCAD’s native Manifold kernel (build time only)
- [`just`](https://github.com/casey/just) (optional)

```sh
just dev    # Launch the editor
just test   # Run workspace tests
just snap   # Write a headless snapshot to target/scadence.png
```

Run `just check` for formatting, Clippy, and tests. On macOS, `just bundle`
builds a local `target/Scadence.app` with the Finder and Dock icon. This local
bundle is not notarized or prepared for redistribution. To regenerate the app
icon from the [SVG logo](assets/scadence-logo.svg) on macOS, run:

```sh
sips -s format png -z 1024 1024 assets/scadence-logo.svg --out crates/app/assets/scadence.png
```

Scadence starts with no project or file open. Choose **Open Project…** on the
welcome screen to browse a folder, or **Open File…** to open a file directly.
Markdown and other UTF-8 text files open in the editor without a 3D preview.
**New File…** and **File → New** (`⌘N`) open a clean `Untitled.scadence` model.
**Save** (`⌘S`) prompts for a name on an untitled buffer;
**Save As…** (`⇧⌘S`) saves to a new path. `*` marks unsaved edits in the tab
and window title. Use **File → Close Tab** (`⌘W`); a dirty tab offers Save,
Discard, or Cancel. The preview follows the active tab and updates after a short
pause in typing without saving the source.
Relative includes and imports use the opened file's folder. Saving a dependency
in Scadence refreshes the active model; affected background tabs refresh when
selected. External edits are not watched. Drag to orbit,
scroll to zoom, or use **View → Fit Model** (`⌘0`). The adaptive XY grid and colored XYZ axes mark
the model origin. Hover over the beveled view cube to highlight a face, edge,
or corner, then click to snap to that view. A failed render keeps the previous
mesh visible and marked stale. A valid SCAD file with no geometry shows an
empty viewport instead of an error.

Open **Customize** on a SCAD tab to adjust top-level numeric and boolean
parameters. The panel uses OpenSCAD group headings, descriptions and numeric
ranges. Changes apply to the live preview, are kept per tab, and don’t modify
the source file. **Reset** restores the source defaults.

### Visual modeling preview

Use **File → New** or open [`.data/example/visual-plate.scadence`](.data/example/visual-plate.scadence).
Choose **Sketch**. From an oblique view, hover the three unlabeled squares to
preview the **XY**, **XZ**, or **YZ** grid, then click a square or choose one with
**Tab** and **Enter**. An exactly face-on view enters its plane directly. To
edit an existing sketch, select it in Items before choosing Sketch.
Press **L** for Line or **R** for Center Rectangle with the viewport focused. Pick the rectangle center, then
click a corner or use **Tab** to enter width and height and **Return** to commit.
Line continues from the last endpoint with each click. Press **Escape** to end
the chain without removing any segment; Line stays armed so you can start a
separate chain. Hold **Shift** after the first point to
keep a Line horizontal or vertical, or to make a Center Rectangle square.
**Grid** is on by default and shows the spacing of the minor grid lines as
you zoom. It snaps pointer placement, not typed dimensions, and is separate
from the geometry magnet. **Escape** cancels a draft first, then exits
sketching. After exiting, select a filled region and choose **Extrude**.
Positive distance follows the plane's local normal: **+Z** for XY, **−Y** for
XZ, and **+X** for YZ.

Open or close the left **Items** drawer from the viewport toolbar. Its
**Sketches** and **Bodies** groups support right-click actions: Show/Hide,
Rename, and Delete. Hover an item to reveal its eye icon. Hidden items are
dimmed, and saving the `.scadence` file remembers their visibility without
changing the model.
Open **History** with the clock icon next to Fit Model, then expand a sketch or
extrusion to edit its properties. Press Return or leave a field to commit its
value or expression. The **Code** icon in the top-left toolbar toggles the
editable source;
change top-level parameters there (for example `const height = 30;` when the
extrusion uses `height / 2`). Save the model as one `.scadence` file.

Scadence Script supports multiple sketches and independent bodies.
Use `extrude(sketch, { distance })` or **Solids → Box** to create a solid. Open [the plate-and-fixture example](.data/example/plate-and-fixture.scadence)
to try two bodies. Rename and visibility are item settings, not step properties.

Select a body in Items and choose **Split**. Use **World XY Plane** or the
**Top** face of another box. [The split-plate example](.data/example/split-plate.scadence)
uses `split(body_1, fixture.face("top"), { keepTargetId: true })`; changing
`fixtureHeight` moves the cut. For a fixed or tilted world plane, use
`plane({ point: [30, 0, 5], normal: [0.1, 0, 1] })` as the second argument.
Split creates one History step with two outputs. Both inherit the source name
by default. `keepTargetId: true` retains the negative side’s original body ID;
`"positive"` retains it on the other side. If the plane misses, the previous
preview stays visible and is marked stale.

To cut a pocket, select a body, choose **Subtract**, then pick a solid cutter.
Turn on **Keep Removed** to retain the cut-out material as its own body; the
cutter stays unchanged. See [the pocket example](.data/example/subtract-pocket.scadence).
**Intersect** keeps the overlap instead; **Keep Removed** retains the part of
its target outside the cutter. If the bodies don't overlap, Scadence keeps
the last good preview and reports the failure. See [the overlap example](.data/example/intersect-overlap.scadence).

The [SKÅDIS-style pegboard](.data/example/skadis-pegboard.scadence)
uses a rounded panel sketch, two offset slot sketches, and two Linear Patterns.
To build a simpler pegboard with Code closed, draw a **Slot** in Sketching,
extrude it, select the solid cutter, and open **Linear Pattern**. Set X and Y
counts and spacing for one set of rows, repeat with an offset slot for the
staggered rows, then **Subtract** both patterns from the panel.
Count includes the seed; a count of one leaves that axis unchanged.
`python3 -B scripts/check-pegboard-ui.py` exercises this workflow and saves
the generated model and screenshot under `target/pegboard-ui/`.
With Code closed, open **Parameters** and change **Slots per row** from 5 to 6
to grow the board from 200 to 240 mm wide and from 50 to 60 through-slots.
Type a value and press Return or leave the field to commit; Escape discards
the draft. For inputs with a step, **−/+** move one increment and stop at
the declared limits. Undo and Redo work with Code closed, and Save writes
the value back to the model.

Expose a numeric constant with `const holes_x = parameter(5, { label: "Slots per row", description: "1–20 slots per row", min: 1, max: 20, step: 1 });`.
The options are optional. The drawer shows the description below the label and input.
A step is measured from the minimum or from zero.
Ordinary constants and derived expressions stay in Code. The pegboard is a
simplified example, not a migration of the detailed OpenSCAD model.

**Snap** (the magnet in the viewport toolbar) starts on for each model tab.
In Sketch mode, the active sketch shows hollow rings for endpoints and corners,
purple squares for edge midpoints, blue dots for centers, crosses for
intersections, and a green mark for the local origin. These markers disappear
when you exit sketching.
When drawing a **Line**, hover a marker to see its type, then click to snap.
Linked points follow their source geometry; a crossing marked **Intersection
(fixed)** is stored as a coordinate because its edge pair crosses more than
once. Turn off both the magnet and Grid for free placement without changing
any existing links.

Click a visible enclosed sketch region to select it in the viewport and
highlight its sketch in **Items**. Click a visible sketch in **Items** to
edit it or switch from another sketch.
Unselected sketch regions are blue with dark-blue borders. Hover and selection
use orange.
**Shift-click** adds or removes regions. To extrude the selected regions of one
sketch, choose **Extrude**, then drag the arrow, use the distance field’s **−/+**
buttons, or type the distance in millimeters. The arrow and step buttons use
the zoom-dependent grid step when Grid Snap is on; typed distances stay exact.
Press **Enter** or **Tab** to commit, or **Escape** to cancel. Clicking away,
orbiting, and panning leave the draft open.

**Solids → Box** waits for a click to place its base corner on the selected
sketch's plane (world XY when no sketch is selected). Picking a point doesn't
rotate the view, and canceling a draft leaves the source unchanged.

Extrude selections follow sketch dimensions. If a boundary is removed, History
offers **Reselect Face** on the affected Extrude; the sketch and independent
bodies stay editable.

Right-drag in the viewport to pan without rotating or selecting anything.
Double-click the view cube to restore the default orientation without changing
zoom or pan.
The world axes extend from the origin in the positive directions, and the
perspective grid fades toward the horizon. The selection count appears at
the bottom center of the viewport.
Open **Appearance** in the viewport toolbar to adjust **Projection**. The
floating panel starts at **50° Perspective** on a new tab. Set it to **0°**
or choose **View → Orthographic** to remove perspective. Click outside the
panel to close it. Zooming out moves the perspective camera back, reducing
the close-up skew. Orbit and zoom leave the Projection setting alone.

To bevel a box, click a visible edge and **Shift-click** to add or remove
other edges on that body. Choose **Chamfer**, enter the setback, and press
Return or **Apply**. Escape cancels. The same setback is measured along
both faces adjoining each selected edge. It must be positive and less than
half of each box dimension perpendicular to the edge.

The operation keeps the body's name and creates one editable History step.
Its named edges follow box dimension changes. This first version supports
boxes and box-shaped results of solid-face Extrude, not curved edges or
edges on a chamfered result. See the [Chamfer example](.data/example/chamfer-box.scadence).

Choose **Fillet** instead for a round edge, then enter a **Radius**. The same
size limit applies. At a box corner, you can round one edge or all three
meeting edges; selections with exactly two are rejected instead of leaving
a crease or rounding an unselected edge. The [rounded box example](.data/example/fillet-box.scadence)
fillets all 12 edges and exposes its radius in **Parameters**. Click a flat face
or a rounded box’s fillet band or corner to select it in cyan. Cylindrical
walls, such as a slot end, are selectable as a single face too. Rounded surfaces
use smooth shading with visible face boundaries, not a wireframe mesh.
Click a visible seam between solid faces to select it in cyan, and
**Shift-click** to add or remove seams. This also works on sketch extrusions
and finished chamfers and fillets. A visible seam can be selectable without
supporting a new edge treatment.

A rounded box with all four vertical corners filleted can also have its
**top outside rim** chamfered or filleted, including after internal Subtract
cuts. Click any top outside edge and choose **Select Outer Rim**, then
choose **Chamfer** or **Fillet**. Treating the outside rim leaves
the lower rim and slot openings unchanged. To treat one through-slot, click
a top lip edge, choose **Select Slot Rim**, then choose **Chamfer** or
**Fillet**. This follows the slot cutter and its pattern instance, without
changing neighboring slots or the back opening. To treat just one rounded
end of a slot, select its curve and choose **Chamfer** or **Fillet** directly.
The cut stops where that end meets the straight sides. Arbitrary Boolean
edges aren't treatment targets yet. The four original straight
top seams of a rounded blank are an exception: select just one to use
**Fillet** or **Chamfer** after internal Subtract cuts. The edit follows the named top and side
planes and reports a broken reference if a cut interrupts the seam.
Straight cap edges on a convex sketch extrusion, including diagonal edges
that survive **Subtract**, also offer both tools. History keeps the cap and
the named sketch boundary as the two face references. A straight edge
created by a rectangular through-cut also works: select one lip edge to
Fillet or Chamfer it. The edit follows the panel cap and the named side
of its cutter. **Shift-click** supported straight seams to treat them in
one operation. A circular through-hole cut by a cylinder supports either
treatment on its top rim. **Select All Slot Rims** selects the intact slot
openings on one body; the amount applies to all of them in one History step.

On supported edge selections, drag the two-way handle **outward to Fillet**
or **inward to Chamfer**. Crossing zero changes the operation. **Enter**
applies the current valid preview, and **Esc** cancels. Click a face made
by a treatment and choose **Edit Fillet** or **Edit Chamfer** to update
that exact step, even if another treatment followed it. When a face can't
be tied to one step, use **History**. Selecting the whole body still offers
**Edit Latest Fillet/Chamfer** when its most recent step is a treatment.

On solids, hover to see a planar face's cyan perimeter. Click to select that
face, or double-click to select its whole body. Cyan marks both hover and selection. **Shift-click** toggles a face;
**Shift-double-click** adds the body to the current selection. These gestures
only change selection, not the model.

Select any full face of a rectangular solid (created by Box or by extruding
a rectangle), a supported cap, or a straight side wall of a convex sketch
extrusion. The wall can be diagonal and can come from an XY, XZ, or YZ
sketch. Its adjoining straight edges meet the repositioned wall; a move
that would collapse or cross the outline is rejected.
**Extrude** pulls it outward with a positive distance or pushes it inward
with a negative distance. It resizes the selected body, keeps its item ID,
and must leave some thickness. The saved face follows the box or sketch
profile. Unsupported faces show a hint without changing the model.

When the resized body overlaps exactly one other visible body, choose
**New Body** (keep the bodies separate), **Union** (default), **Intersect**,
or **Subtract**. Subtract cuts the resized body without changing its neighbor.
Touching faces alone don't count, and multiple overlaps leave the resize
separate. Sketch-region Extrude still uses a positive distance and creates
a new body.

`view({ items: { body_1: { name: "Plate", visible: false } } });` stores names
and visibility by item ID, independently of History and geometry. An item is
visible unless `visible` is `false`. JavaScript imports and arbitrary execution aren't
supported yet. The earlier `.scadx` format no longer opens as a model; existing
files are left unchanged and can still be opened as text. Ordinary `.scad`
files keep their OpenSCAD workflow.
After building the app on macOS, run `python3 scripts/check-visual-model.py`
for the scripted round-trip check and `target/visual-modeling.png` snapshot.

OpenRSCAD implements the OpenSCAD language independently. Some models may
render differently or use unsupported features; see its
[compatibility notes](https://github.com/matthova/openrscad/blob/1a45bd33f2886c32bda32fe6e8358a67ab03f5ef/COMPAT.md).

Rune is pre-release, so its Git dependency is pinned to one revision.

## License

Scadence's source and original assets are licensed under the [MIT License](LICENSE).
Dependencies retain their own licenses, including Rune ([third-party notices](https://github.com/anomalyco/rune/blob/32ca207562f0f043d00773373f914f389ac7dc34/THIRD_PARTY_NOTICES.md)),
OpenRSCAD (MIT or Apache-2.0), and `manifold-rust` (Apache-2.0). Before distributing
compiled builds, include the applicable dependency license texts, copyright
notices, and asset notices for the chosen platform and features.

