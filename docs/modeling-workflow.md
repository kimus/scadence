# Scadence modeling workflow

This guide describes the intended interaction, not the current implementation or a commitment to ship every tool in one change.

## Modeling and Sketching

- **Modeling** is the default. The viewport toolbar starts with **Sketch** and **Solids**. Start Solids with **Box**; show **Extrude** and other geometry operations when the selection supports them rather than duplicating them in the toolbar.
- Click **Sketch** with an existing sketch selected in Items to edit it. Otherwise, an exactly face-on world view identifies its plane. In an oblique view, ask the user to pick a plane using viewport tiles. Start with **XY**, **XZ**, and **YZ**. Do not silently reuse a different sketch just because it lies in the same plane.
- With a **planar sketch region** selected, **Space** looks straight at its plane and edits the owning sketch. With a **named box face** selected, Space faces it from the outside and edits its attached sketch, or prepares a new sketch if there is none. If several sketches are attached, ask which to edit. Curved faces do not supply a plane. Space must not intercept typing in Code or fields.
- Entering Sketching aligns the camera face-on and shows **Exit Sketching**, the active sketch and plane, and the drawing tools. It does not write an empty sketch. The first completed drawing creates the sketch and drawing in one undoable edit; every later drawing is its own edit within that sketch.
- **Exit Sketching** returns to the Modeling toolbar and keeps the view. **Escape** cancels an unfinished drawing first, then exits when there is no draft. Neither action discards committed drawings.

## Confirming viewport tools

Drag the arrow on a supported solid face or sketch region to start Extrude.
Pull a solid face outward or push it inward. The Chamfer/Fillet handle follows
the most recently picked edge that is still selected. Dragging the Extrude
arrow from a selection starts at zero.

Tool dimensions are editable and have minus and plus buttons. Put the field
beside the handle when a tool has one. The buttons adjust the draft without
committing it; typed values stay exact.

Draft tools use keyboard confirmation rather than Apply and Cancel buttons.
Keep the draft panels free of shortcut reminders.
**Enter** confirms a valid current draft. **Tab** goes to the next editable
field and confirms only from the last field; **Shift+Tab** moves backward
without confirming. **Esc** cancels the draft. An invalid or pending preview
stays open and explains why it cannot be committed. Clicks outside the input,
changing the selection, orbiting, and panning never commit the draft.

While a tool previews changes, the viewport render badge continues to show
the last committed model. A tool can show a relevant error or explain why
confirmation must wait, but draft rebuilds do not change the render statistics.

## Drawing tools

Start with **Line**, **Rectangle**, and **Slot**. **L** arms Line, **R** arms Rectangle, and **S** arms Slot. Line commits each segment independently and starts the next at its linked endpoint. Escape ends the chain without removing committed segments; Line stays armed to start another chain. Sketch shortcuts apply over the viewport, not while typing in Code or a field. Show the keycap beside each available tool’s name. Tools that are not implemented do not appear in the toolbar.

The active tool button has a **white background and dark icon**; inactive buttons stay dark, with a subtler hover highlight. A tool with modes has a small chevron and a dimmed current-mode label below its name. Update the label immediately whether the mode is chosen from the submenu or with a shortcut. Floating submenus dismiss on outside click.

### Floating tool hints

Show a small, non-blocking hint at the **top center of the viewport** while a tool is armed or the plane picker is open. It gives the next action and updates as the user progresses. For example:

- Plane picker: “Select a plane to start sketching.”
- Line: “Click the start point.” then “Click the end point.”
- Diagonal Rectangle: “Click the first corner.” then “Click the opposite corner, or enter dimensions and press Return.”

Use the hint instead of repeating placement instructions in the toolbar. Hide it when the tool is disarmed or the plane picker closes. Video or animated help can wait.

### Rectangle

| Mode | Placement |
| --- | --- |
| **Center** (default) | Pick the center, then a corner. |
| **Diagonal** | Pick opposite corners. |
| **3 Points** | Pick two points to define an edge, then use a third point to set the perpendicular size. The rectangle can be rotated without rotating the sketch plane. |

When Rectangle is already armed and no point has been placed, repeated **R** cycles **Center → Diagonal → 3 Points → Center**. Once a draft starts, keep its mode until it is committed or canceled. Show live width and height in the viewport. The proposed exact-entry interaction is **Tab** to move between dimensions and **Return** to commit.

Use **T** to arm Trim; choose Extend from the Sketch toolbar. Hover previews the span to be removed or added. Clicking commits that exact preview as one undoable edit and leaves the tool armed. Both act on standalone straight lines against actual sketch boundaries. A blocked dependency or ambiguous target leaves the sketch unchanged.

The references also show **A** Arc, **I** Spline, **C** Circle, **G** Polygon, and **P** Project. Treat these as candidates for those tools when added.

### Slot and Linear Pattern

Slot starts at its center point. The second pick sets direction and the center
of one rounded end; the third sets width perpendicular to that axis. Use the
dimension fields to type an exact width and end-to-end length. Hold Shift
during the second pick to keep the axis horizontal or vertical.

Linear Pattern appears for one selected solid body. Enter repeat counts and
spacing on X, Y, and Z, then create the pattern as one undoable edit. Count
includes the original; axes with a count of one do not repeat.

## Sketch colors, snapping, and selection

While a drawing tool is active, use a **white crosshair** over the viewport and an orange draft. After commit, show blue sketch lines with **no fill while editing**. Use hollow blue rings for corners and endpoints, small purple midpoint markers, and distinct shapes for other snap sites. The active sketch has a green **local (0, 0) origin** snap; if it coincides with another marker, show just the origin there.

With a drawing tool active, hovering near a real line highlights the line orange and places a larger purple **bullseye** at the candidate along the line. An explicit point, such as an endpoint or midpoint, takes priority over an arbitrary point on the edge. For Line endpoints, save a geometry link when the point can be named reliably, so it follows sketch edits.

**Snap to Guides** is off by default and independent from direct geometry snapping and the grid. With a drawing tool armed, briefly hover over a straight edge, endpoint, or midpoint to pick up a reference; show a purple diamond on pickup. Keep the two most recent distinct references. A straight edge supplies unbounded outward extensions; an endpoint or midpoint supplies infinite horizontal and vertical alignment guides in the sketch plane. Two picked points also supply a full guide through both at their exact angle. Near an eligible snap, show dark purple guide strokes clipped to the viewport. Existing snap dots win first, then crossings of two guides or a guide and a sketch line, then a point along an edge, a single guide, and the grid. Store guided points as exact coordinates without storing a guide or adding a link or constraint. Clear references after point placement, **Esc**, switching tools or sketches, disabling guides, or invalidating the source geometry. Guides do not trim or extend authored lines.

On exit, hide editable snap markers and fill closed regions. Open paths retain blue outlines with no fill. Outside Sketching, hover hints are visual only and never act as snap targets:

| Closed region state | Fill | Border | Dots |
| --- | --- | --- | --- |
| Idle | Translucent blue | Blue | None |
| Hovered | Orange | Orange | Blue corner and center hints |
| Selected, pointer away | Lower-opacity orange | Blue | None |
| Selected and hovered | Brighter orange | Orange | Blue corner and center hints |

Hover picks the enclosed region under the pointer, not every drawing that contributed to its border. Clicking selects the region and offers **Extrude**; moving away does not clear selection. Solid hover and selection remain cyan.

## Decisions to settle before implementation

- **Face references:** Attached sketches use the center and outward normal of a named face on a specific box step. They follow dimension edits to that step; later features do not silently replace the anchor. Other planar patches remain viewport selections only until they have stable references.

Defer Units & Grid controls, arbitrary planes and face references, and a general constraint solver. Capture implementation in smaller changes once the remaining behavior is settled.
