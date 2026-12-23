## Context

`crates/openscad/src/model.rs` currently stores one optional rectangle sketch. Extrude resolves that sketch; preview lowers its outline separately. Solid features already use source bindings, stable body IDs, and consumed inputs. `model/boolean.rs` and `render_model` handle Subtract against a current solid and render separate meshes. `crates/app/src/modeling.rs` generates the existing rectangle and extrusion statements and uses source spans for editable History fields.

## Goals / Non-Goals

**Goals:** Prove a native, code-authored SKÅDIS-style board and keep the model and source spans suitable for viewport authoring later. Retain the current native viewport and OpenRSCAD renderer.

**Non-Goals:** New viewport drawing and picker tools, region selection, arbitrary or face-linked planes, circular and path patterns, multi-input Boolean actions, direct pattern Boolean result modes, chamfers, full `.scad` parity, and a unit selector or conversion system.

## Decisions

- **Sketch owns the plane and drawings.** Use `sketch({ plane, drawings: [...] })` with nested `rectangle(...)` and `slot(...)` drawing calls. Omit the plane for world XY; use `plane({ origin: [0, 0, -1], directions: XY_DIRECTIONS })` for the parallel cutter sketch. Support the standard XY directions for this milestone; reserve rotated planes and other direction syntax for later. `at` means rectangle corner or slot center, and slot `angle` is local and measured in degrees. Keep the existing standalone rectangle declaration as valid shorthand for a one-drawing XY sketch so the existing viewport workflow keeps working. Do not select or combine drawings implicitly when extruding.
- **Units default to millimeters.** No declaration or unit conversion is required in the shipped script. Negative corner radii and radii above half the shorter side are invalid, not clamped; zero keeps square corners. A slot length includes its rounded ends and must be at least its positive width.
- **Model one repeated solid set.** Use `pattern(seed, { type: "linear", x: { count, spacing }, y: { count, distance } })`, with optional `z` using the same options. The default origin is the center of the seed bounds, so the first instance has zero translation. Lower the set to one reusable SCAD body with translated instances; resolve Subtract against that body using the existing path. Consume the seed binding and give the set its own item ID. Reject non-integral or nonpositive counts and invalid fields, and bound the total instance count before expanding geometry. A count of one produces only the seed at zero offset, without dividing by zero. No special stagger form or list of independent cutter items is needed.
- **Use observable, stable operations.** Keep one History step per top-level Sketch, Extrude, Pattern, or Subtract. Preserve expressions and source spans rather than replacing them with evaluated numbers. In the example, use two slot sketches with centers `[30, 10]` and `[10, 30]`, each patterned with 40 mm spacing along both X and Y. Extrude cutters from Z = -1 to Z = 6 through the 5 mm panel. Chain two Subtract steps and key `view.items` by the original panel ID and the two pattern IDs.

## Risks / Trade-offs

- Multiple sketches affect Items, outline preview, dependency checks, and History, not just parsing → key sketches by binding and exercise both the new form and existing one-rectangle UI in regression checks.
- The cutter set can contain disconnected solids and many instances → verify Subtract against the entire set and bound pattern expansion before geometry evaluation.
- A slot count alone can hide a capped cut → validate actual open centerlines through the panel at both fixture sizes, in addition to dimensions and the save/reopen workflow.
