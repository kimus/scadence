## 1. Sketches and extrusion

- [x] 1.1 Model multiple plane-owned sketches and their drawing spans; parse default and offset XY planes while keeping existing standalone rectangle documents editable.
- [x] 1.2 Lower rounded rectangles, straight slots, and extrusion from a named one-profile sketch to SCAD; test offset geometry, dimensions, and invalid or ambiguous inputs.
- [x] 1.3 Update outlines, Items, deletion guards, and History for multiple sketches and their consuming features without changing the existing viewport drawing flow.

## 2. Linear Pattern and Subtract

- [x] 2.1 Parse and lower solid Linear Patterns along X/Y/Z with spacing or total distance, including safe count limits and single-instance axes; test placement and invalid inputs.
- [x] 2.2 Show one History step and one item per pattern, track consumed seed bindings and stable output IDs, and verify that Subtract cuts with every disconnected occurrence while retaining its target ID.

## 3. Example and verification

- [x] 3.1 Add and document the new `.scadence` pegboard with two Linear Patterns and two Subtract steps, leaving the original `.scad` untouched.
- [x] 3.2 Add a geometry test for 200 and 240 mm widths, 10 rows, and 50 and 60 open centerlines with no blocked through-slots.
- [x] 3.3 Script the code edit and save/reopen workflow, verifying History, body identity, names, and hidden cutters; run `just check` and the existing scripted visual-modeling suite.
