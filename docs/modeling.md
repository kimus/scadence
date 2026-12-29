# Modeling guide

[Scadence README](../README.md) · [Files and preview](files.md) · [Development](development.md)

## Try a model

1. [Build and launch Scadence](development.md#build-locally).
2. Open [the finished pegboard](../examples/pegboard-finished.scadence).
   Expand a step in **History** to see how it was built, or turn on **Code**
   to see the same model in the Scadence language.
3. Try the [parametric pegboard](../examples/skadis-pegboard.scadence)
   next. In **Parameters**, change **Slots per row** from 5 to 6. The panel
   grows from 200 to 240 mm wide and from 50 to 60 slots without opening Code.

To start from scratch, choose **File → New**, then **Sketch**. Draw a closed
profile, exit Sketching, select the region, and choose **Extrude**.

## One model, three ways to work

- **Viewport:** Sketch, extrude, push or pull supported faces, and apply
  fillets or chamfers to supported edges.
- **History:** Edit a modeling step's dimensions or expressions without
  rebuilding the part by hand.
- **Scadence language:** The declarative, JavaScript-like language describes
  sketches, solids, patterns, and other parametric operations. Use Code to
  edit a model directly or expose values in the Parameters panel.

Here's one of the two slot patterns from the finished pegboard:

```js
const pattern_3 = pattern(body_2, {
  type: "linear",
  x: { count: 5, spacing: 40 },
  y: { count: 5, spacing: 40 }
});
```

## Start a sketch

Use **File → New** or open [`examples/visual-plate.scadence`](../examples/visual-plate.scadence).
Choose **Sketch**. From an oblique view, hover the three unlabeled squares to
preview the **XY**, **XZ**, or **YZ** grid, then click a square or choose one with
**Tab** and **Enter**. An exactly face-on view enters its plane directly. To
edit an existing sketch, click it in Items.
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

## Items, History, and Code

Open or close the left **Items** drawer from the viewport toolbar. Its
**Sketches** and **Bodies** groups support right-click actions: Show/Hide,
Rename, and Delete. Hover an item to reveal its eye icon. Hidden items are
dimmed, and saving the `.scadence` file remembers their visibility without
changing the model.
Open **History** with the clock icon next to Fit Model, then click a step to edit its properties. Only one step is open at a time. Press Return or leave a field to commit its
value or expression. The **Code** icon in the top-left toolbar toggles the
editable source;
change top-level parameters there (for example `const height = 30;` when the
extrusion uses `height / 2`). Save the model as one `.scadence` file.

The Scadence language supports multiple sketches and independent bodies.
Use `extrude(sketch, { distance })` or **Solids → Box** to create a solid. Open [the plate-and-fixture example](../examples/plate-and-fixture.scadence)
to try two bodies. Rename and visibility are item settings, not step properties.

## Split and Boolean operations

Select a body in Items and choose **Split**. Use **World XY Plane** or the
**Top** face of another box. [The split-plate example](../examples/split-plate.scadence)
uses `split(body_1, fixture.face("top"), { keepTargetId: true })`; changing
`fixtureHeight` moves the cut. For a fixed or tilted world plane, use
`plane({ point: [30, 0, 5], normal: [0.1, 0, 1] })` as the second argument.
Split creates one History step with two outputs. Both inherit the source name
by default. `keepTargetId: true` retains the negative side’s original body ID;
`"positive"` retains it on the other side. If the plane misses, the previous
preview stays visible and is marked stale.

To cut a pocket, open **Subtract**. Pick the body to keep (**+**) and one or
more cutters (**−**) directly in the viewport or from the tool's body list.
With several bodies selected, the largest by volume starts as the **+** target
and the others as **−**. A single selected body starts as the target with no
cutters. Click a body to add it, then click its **+** or **−** badge to switch
roles. Each **+** target is cut by all **−** cutters. The **×** beside a body in
the tool list removes it from the operation. With **Keep Removed** off,
cutters are transparent in the preview. Click **Apply Subtract** to save the
cut, or press **Esc** to cancel. **Intersect** uses the same roles and preview;
it keeps only the volume shared by the target and the selected bodies.
Turn on **Keep Removed** to retain the cut-out material as its own body; the
cutter stays unchanged. See [the pocket example](../examples/subtract-pocket.scadence).
**Intersect** keeps the overlap instead; **Keep Removed** retains the part of
its target outside the cutter. If the bodies don't overlap, Scadence keeps
the last good preview and reports the failure. See [the overlap example](../examples/intersect-overlap.scadence).

## Linear Pattern and Parameters

The [SKÅDIS-style pegboard](../examples/skadis-pegboard.scadence)
uses a rounded panel sketch, two offset slot sketches, and two Linear Patterns.
To build a simpler pegboard with Code closed, draw a **Slot** in Sketching,
extrude it, select the solid cutter, and open **Linear Pattern**. Set X and Y
counts and spacing for one set of rows, repeat with an offset slot for the
staggered rows, then **Subtract** both patterns from the panel.
Count includes the seed; a count of one leaves that axis unchanged.
On macOS, `cargo test --locked -p scadence --test headless_ui pegboard_from_blank_document`
exercises this workflow. See [the development guide](development.md#check-file-opening-and-build-movie-export)
to save the generated model, screenshot, and UI recording.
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

## Snapping and guides

**Snap** (the magnet in the viewport toolbar) starts on for each model tab.
In Sketch mode, the active sketch shows hollow rings for endpoints and corners,
purple squares for edge midpoints, blue dots for centers, crosses for
intersections, and a gray diamond for the local origin. These markers disappear
when you exit sketching.
When drawing a **Line**, hover a marker to see its type, then click to snap.
With **Grid** on, sliding along a straight edge snaps to grid lines without
leaving the edge. On a slope, the grid steps follow the edge’s dominant axis.
Linked points follow their source geometry; a crossing marked **Intersection
(fixed)** is stored as a coordinate because its edge pair crosses more than
once.

**Snap to Guides** is off by default. With a drawing tool armed, briefly hover
over a straight edge, endpoint, or midpoint until a purple diamond marks the
reference. An edge gives you a temporary extension; a point gives you horizontal
and vertical alignments in the sketch plane. Pick up a second reference to snap
where two guides cross. Two picked-up points also give you a guide through both
points at their exact angle. Guides have no distance limit: when you approach one,
its dark purple stroke extends to the viewport boundary.

Near a crossing, a guide snaps exactly where it meets another guide or a
sketch line and shows an **Intersection** tooltip. Existing snap dots take priority; otherwise crossings win over
sliding along an edge or guide. Grid snap is the fallback. The three toggles
are independent. Placing a point, pressing **Esc**, switching tools or sketches,
or turning guides off clears the references. Only the exact point coordinates
are saved—not guide lines, links, or constraints. Unlike an editing tool, guides
never lengthen or cut a sketch line.

## Trim and Extend

With a sketch open, press **T** for **Trim**, or choose **Extend** in the Sketch
toolbar. Hover the part of a line you want to trim, or hover near the end you
want to extend. The viewport highlights what will be removed or added. Click
to make the edit; each click is one undo step. **Esc** clears the preview.

Trim cuts at real crossings. Click the span beside a crossing, not the crossing
itself. Clicking between two crossings removes the middle and leaves both outer
pieces. Trim removes the whole line if there are no interior crossings.
Extend stops at the first real boundary forward
from the chosen end. Both tools edit standalone straight lines. Rectangles and
slots can stop an edit, but stay intact. Temporary guides and construction
lines are not boundaries.

Changed endpoints are saved as exact coordinates and do not follow the boundary
if it moves later. If an edit would move or remove another line's snap anchor,
its endpoint stays where it is and becomes a fixed coordinate. A line crossing
an extruded slot can still be trimmed if the edit leaves the extrusion's saved
boundary unchanged. Remove any saved constraint on a line before trimming,
extending, or deleting it.

Use **Select** (**V**) to click a sketch line. **Shift-click** to add or remove
lines from the selection, then press **Delete** or **Backspace** to remove them
in one undoable edit. Other lines keep their positions if a snap link is removed.
Lines that define an extrusion boundary still cannot be deleted.

While editing a sketch, the viewport updates the curves and snap points without
rebuilding downstream solids. Existing bodies keep their last preview until
you leave Sketch.

## Constrained sketches

Open the [constrained bracket](../examples/constrained-bracket.scadence) and change
**Bracket width** in Parameters. Both mounting holes move as needed to keep their
12 mm edge offsets and their common radius. The Extrude step keeps its selected region.

In Sketch, use **Free Line**, **Circle** (center, rim), or **Arc** (center, start,
end), then choose **Constraints**. Click a point or curve and Shift-click to
select a second one. The available relations depend on that selection. Driving
lengths, horizontal and vertical offsets, and radii can use a model parameter or
an expression. A constraint row highlights its geometry; a driving row can be
edited, and any row can be removed. Explicitly locked points have a green dot;
the sketch origin is a gray diamond. Click a green dot in Select or Constraints
to see its lock icon and **Unlock** it without
removing other relations. Free Line saves numeric endpoints rather than
directional snap links; snapping alone does not save a solver relation.

The first set covers fixed points, coincidence, horizontal/vertical,
parallel/perpendicular, concentricity, equal lengths or radii, and line-to-arc
tangency. Tangency must meet the drawn line and arc, not just their extensions.
An under-constrained sketch can still extrude if it defines a closed region.
Redundant compatible relations are reported; conflicting edits from Sketch do
not commit. Conflicts entered in Code or through a parameter can be repaired
without losing the source. General point-on-object, symmetry, angles, splines,
and automatic constraints from snapping are not part of this first pass.

## Sketch selection, face attachments, and Extrude

Click a visible enclosed sketch region to select it in the viewport and
highlight its sketch in **Items**. Click a visible sketch in **Items** to
edit it or switch from another sketch. With focus in the viewport, **Space**
on a selected region opens its sketch. On a named box face, **Space** opens
the attached sketch, offers a choice if there are several, or starts one on
the first drawing. Attached sketches follow dimension edits to the referenced
box step and extrude outward. Arbitrary faces cannot be attachment targets yet.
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

Extrude selections follow sketch dimensions and refer to the curves that form
each saved loop, not other lines that happen to snap to its corners. A saved
profile can survive a removed snap-only line if its actual boundary still
resolves uniquely. If a boundary is removed, History
offers **Reselect Face** on the affected Extrude; the sketch and independent
bodies stay editable.

## Camera and viewport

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

## Chamfer and Fillet

To bevel a box, click a visible edge and **Shift-click** to add or remove
other edges on that body. Choose **Chamfer**, enter the setback, and press
Return or **Apply**. Escape cancels. The same setback is measured along
both faces adjoining each selected edge. It must be positive and less than
half of each box dimension perpendicular to the edge.

The operation keeps the body's name and creates one editable History step.
Its named box edges follow dimension changes. See the [Chamfer example](../examples/chamfer-box.scadence).

Choose **Fillet** instead for a round edge, then enter a **Radius**. The same
size limit applies. At a box corner, you can round one edge or all three
meeting edges; selections with exactly two are rejected instead of leaving
a crease or rounding an unselected edge. The [rounded box example](../examples/fillet-box.scadence)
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
**Fillet**. This works for a Subtract cutter (including a pattern instance)
or a complete Slot drawn as a hole in an XY sketch and extruded with the
part. You can treat the inside lip after chamfering the outside edges.
The treatment follows its source references without changing neighboring slots
or the back opening. To treat just one rounded end, select its curve and choose
**Chamfer** or **Fillet** directly.
The cut stops where that end meets the straight sides. Arbitrary Boolean
edges aren't treatment targets yet. The four original straight
top seams of a rounded blank are an exception: select just one to use
**Fillet** or **Chamfer** after internal Subtract cuts. The edit follows the named top and side
planes and reports a broken reference if a cut interrupts the seam.
Straight cap edges on a convex sketch extrusion, including diagonal edges
that survive **Subtract**, also offer both tools. History keeps the cap and
the named sketch boundary as the two face references. A right-angle outside
corner between two straight sketch walls supports both tools, including when a
top bevel has shortened the corner. A straight edge created by a rectangular
through-cut also works: select one lip edge to
Fillet or Chamfer it. The edit follows the panel cap and the named side
of its cutter. **Shift-click** supported straight seams to treat them in
one operation. A circular through-hole cut by a cylinder supports either
treatment on its top rim. **Select All Slot Rims** selects the intact slot
openings on one body; the amount applies to all of them in one History step.

A complete convex rim on an axis-aligned outer face also supports both tools,
including the outside rim of a raised slot. **Shift-click** its edges, or use
**Select Outer Rim** or **Select Inner Rim** when the loop is unambiguous. The
step follows the named face and its actual contour as dimensions change. The
wall must stay perpendicular through the setback, and the offset must not
collapse the rim or cross another opening. For a face with multiple holes, use
supported named opening references rather than an unnamed inner rim.

On supported edge selections, drag the two-way handle **outward to Fillet**
or **inward to Chamfer**. Crossing zero changes the operation. While a box-edge
or straight-seam treatment is open, click compatible edges on the same body
to add or remove them without applying. The preview stays neutral and the
selected edges remain highlighted. **Enter**
applies the current valid preview, and **Esc** cancels. Click a treated face to
highlight all visible faces made by that step. Drag the handle on the picked
face to adjust the existing radius or distance, or choose **Edit Fillet** or
**Edit Chamfer** to type an amount. Edit expression-driven amounts in History.
This works even if another finish followed it. Clicking directly on a boundary
still picks the edge. Choose **Move Face**
separately to resize the underlying shape when the target is unambiguous. On a
supported slot treatment, it uses the straight wall or rounded end you picked.
When a face can't
be tied to one step, use **History**. Selecting the whole body still offers
**Edit Latest Fillet/Chamfer** when its most recent step is a treatment.

## Solid selection and push/pull

On solids, hover to see a planar face's cyan perimeter. Click to select that
face, or double-click to select its whole body. Cyan marks both hover and selection. **Shift-click** toggles a face;
**Shift-double-click** adds the body to the current selection. These gestures
only change selection, not the model. Shift-click compatible faces on the
same body to move or extrude them together. Their draft shares one signed
distance and commits as one undoable edit.

### Move Face

Drag a supported flat face or round handle to resize the underlying shape.
**Move Face** rebuilds the chamfers and fillets on the new boundaries at their
original sizes. Try the [finished slotted block](../examples/move-face-block.scadence):
raising the top carries both bevels with it, while widening the block moves only
the outer sides and leaves the slot unchanged.

A single drag keeps the opposite side fixed. Selecting both opposing sides
moves them by the same amount and keeps their center fixed. A rounded slot end
changes the slot's length without changing its width; dragging a straight
slot wall changes the width and rebuilds the tangent ends. Pulling an inner
wall into the opening narrows or shortens it. Rounded rectangles keep their
corner radii; if a rounded patch offers more than one axis, choose one of the
**Move Face · X/Y/Z** actions. Invalid moves stay open and explain what failed.

The driving sketch's dimensions and expressions stay unchanged. A standalone
sketch attached to a moved face of the current box follows that face without
stretching; historical or already-consumed sketch references aren't redirected.

### Extrude Face

Choose **Extrude Face** explicitly when you want to extend the finished surface
and leave the existing finish in place. Select any full face of a rectangular solid (created by Box or by extruding
a rectangle), a supported cap, or a straight side wall of a convex sketch
extrusion. The wall can be diagonal and can come from an XY, XZ, or YZ
sketch. Its adjoining straight edges meet the repositioned wall; a move
that would collapse or cross the outline is rejected.
**Extrude Face** pulls it outward with a positive distance or pushes it inward
with a negative distance. It resizes the selected body, keeps its item ID,
and must leave some thickness. The saved face follows the box or sketch
profile. On a finished XY sketch extrusion, pulling an axis-aligned outer
face extends its actual outline, including any openings in that face. Existing
chamfers or fillets stay where they were; pushing the face trims the finished
body. Use **Move Face** to resize instead. Unsupported faces show a hint
without changing the model.

When the resized body overlaps exactly one other visible body, choose
**New Body** (keep the bodies separate), **Union** (default), **Intersect**,
or **Subtract**. Subtract cuts the resized body without changing its neighbor.
Touching faces alone don't count, and multiple overlaps leave the resize
separate. Sketch-region Extrude still uses a positive distance and creates
a new body.

## Recover a failed History step

A red dot on **History** signals a model error. Open it to see which step
failed and which steps it blocked. If the body had already rendered, its
last good geometry remains visible, marked **stale** and unavailable for
new face or edge picks. Use **Retry Preview** to render again without saving
or editing the file; the warning clears when the model renders successfully.

For a failed **Chamfer** or **Fillet**, open the row and choose **Suppress**
to pass through its input and keep the step for later. **Resume** tries the
original treatment again. **Remove Step** deletes a treatment only when
no later operation directly references its result. Both changes are undoable.
If a saved edge no longer exists, fix the upstream geometry or, after removing
the failed terminal treatment, reselect the intended edges and apply it again.

## Source format and item settings

`view({ items: { body_1: { name: "Plate", visible: false } } });` stores names
and visibility by item ID, independently of History and geometry. An item is
visible unless `visible` is `false`. JavaScript imports and arbitrary execution aren't
supported yet.

For format compatibility, see [Files and preview](files.md). For planned
interactions, see the [modeling workflow](modeling-workflow.md).
