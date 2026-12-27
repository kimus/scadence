# Scadence roadmap

Scadence is native parametric CAD for direct modeling and editable history. The viewport, History, Parameters, and Code work on the same `.scadence` file. Opening and previewing `.scad` with OpenRSCAD remains a separate workflow; it does not convert an OpenSCAD file to editable Scadence history.

## Released baseline

The [latest release](https://github.com/kimus/scadence/releases/latest) is available for Apple silicon; we support the latest macOS. The modeling tools include world-plane and box-face sketching, Extrude, Booleans, Split, Linear Pattern, and Fillet and Chamfer on supported edges. The [finished pegboard](../examples/pegboard-finished.scadence) demonstrates a 200 × 200 mm part with 50 staggered slots and editable History. Windows, Linux, iOS, and Android remain future platform work.

Everything below describes the intended scope, not a promise of availability or dates.

## Feature inventory

| Area | Target capabilities |
| --- | --- |
| Sketch geometry | Lines and chains; center, diagonal, and three-point rectangles; circles, center and three-point arcs, slots, and splines; construction geometry; trim, extend, offset, sketch fillet, mirror, and pattern. |
| Constraints and dimensions | Coincident, point-on-object, horizontal/vertical, parallel/perpendicular, tangent, concentric, equal, symmetric, and fixed. Driving lengths, offsets, angles, radii, and diameters; read-only reference dimensions; named expressions. Show under-constrained, fully constrained, redundant, and conflicting states. |
| Reference geometry | World, offset, face-attached, angled, and three-point planes; work axes and points; projected geometry as either a live reference or a static copy. |
| Solid creation | Box, cylinder, cone, sphere, Extrude, Revolve, Loft between profiles, and Sweep along a path. Create a body or add, cut, or intersect where applicable. |
| Solid editing and repetition | Face push/pull and offset, Shell, Fillet, Chamfer, Split, Booleans, move/rotate, align, scale, mirror, and linear, circular, and along-path patterns. Surface fill and replace-face are advanced tools. |
| Parametric history | Rollback, insertion, suppression, and dependency-safe reordering; broken-reference diagnostics and explicit repair. Preserve undo, expressions, and stable references. |
| Inspection and exchange | Section views; measure distance, radius, angle, and wall thickness; bounds, volume, and printability checks. STL/3MF for printing, SVG/DXF for profiles, and STEP for CAD interchange. Native edit history stays in `.scadence`. |
| Assemblies | Reusable parts and instances, placement, fixed/revolute/slider mates, joint limits, interference checks, exploded views, and a parts list. |
| Drawings | Associative projected and section views, scales, dimensions, annotations, title blocks, and PDF output. |
| Editor and platforms | Search, formatting, completion, navigation, diagnostics, and external-file handling. Other native platforms and a possible browser viewer are separate from the modeling milestones. |

## Implementation chunks

These are related bodies of work, not one release each. Ship smaller tested increments when useful.

| Chunk | Scope | Acceptance example |
| --- | --- | --- |
| 1. Constrained sketches | Core geometry, construction lines, driving dimensions, geometric constraints, solver feedback, and highlighting. Keep current pegboard models working. | Resize a **mounting bracket**. Its equal-size holes retain their specified offsets from the edges after the extrusion rebuilds and the file is saved and reopened. |
| 2. Revolve and curved profiles | Arc and spline editing, tangency, construction axes, and Revolve. A closed section can describe the inside and outside walls without Shell. | Make a **round vase** with a curved shoulder and flared lip. Edit height and mouth diameter through Parameters and reopen the model with its sketch and Revolve history intact. |
| 3. References and reusable features | Face-attached and angled planes, work axes, projected references, move/rotate, mirror, and circular pattern. | Change a **flange** reference plane or bolt count without losing valid references. |
| 4. History and repair | Rollback, insertion, suppression, dependencies, and explicit reselect for broken references. | Edit an early **pegboard** sketch, keep valid downstream operations, and repair an intentionally broken reference without guessing. |
| 5. Freeform solids and advanced finishing | Loft, Sweep, Shell, broader face offsets, and more general fillets and chamfers. Evaluate engine support before promising arbitrary geometry. | Loft a **freeform vase** from a round base to an oval or rounded-square mouth and verify its walls in section. |
| 6. Inspect and exchange | Measurement, sections, and print export can land earlier in parallel. Evaluate STEP separately; a tessellated mesh is not a boundary-representation CAD solid. | Export a printable vase and verify units, closed geometry, and dimensions. Verify STEP separately in another CAD app. |
| 7. Assemblies, then drawings | Part instances and mates first; associative drawing views and annotations after that. | Assemble a bracket and pin, check travel, and produce a dimensioned drawing that updates when the part changes. |

## First milestone decisions

- **Constraints are required.** Snapping helps place geometry; saved constraints must preserve design intent after a parameter edit. Make it clear which interaction creates a lasting relationship.
- **Start with the bracket.** Lines and circles cover its core. Tangent arcs are the recommended addition if they fit the first solver milestone; they also prepare for the vase. The exact initial constraint set and solver are not decided.
- **Protect the sequence:** constraints before Revolve, then Loft and Shell for non-round forms. Keep assemblies and drawings separate from the single-part modeling work.
