# Scadence test project

Open this folder with **Open Project…**, then open `main.scad` from the tree.
The preview should show a rectangular base with two round pegs.

- **Nested include:** Open `lib/dimensions.scad`, change `base_width` from 60
  to 90, save, then switch back to `main.scad`. The base should widen without
  changing the spacing between the pegs.
- **Use:** In `lib/peg.scad`, change the cylinder height from 14 to 22, save,
  then switch back to `main.scad`. Both pegs should grow taller.
- **Unrelated tab:** Open `standalone.scad`, a sphere that does not read any
  other file. Its geometry should be unaffected by either save.

Open `customizable.scad` and click **Customize** to test a bounded peg count,
a visibility switch, and a decimal height step. **Reset** restores the defaults.

Open [`pegboard-ui.scadence`](pegboard-ui.scadence) for the 200 × 200 mm
pegboard from the viewport workflow, with 6 mm fillets on its four vertical
corner edges and 50 staggered slots. The
separate [`skadis-pegboard.scadence`](skadis-pegboard.scadence) is the
parametric, code-first example. [`pegboard-finished.scadence`](pegboard-finished.scadence)
adds a 1 mm outside bevel and a 0.6 mm bevel on all 50 front slot openings.

Open [`move-face-block.scadence`](move-face-block.scadence) to compare **Move Face** and **Extrude Face**. Move the top or an outer side to carry the outer bevels to the new perimeter. Move a straight slot wall or a rounded end to resize the opening without editing its sketch.

For repeatable tests, edit a temporary copy of this folder. Saves made in
Scadence invalidate affected previews, including nested dependencies.
