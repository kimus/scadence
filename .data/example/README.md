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

For repeatable tests, edit a temporary copy of this folder. Saves made in
Scadence invalidate affected previews, including nested dependencies.
