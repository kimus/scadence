## Context

The parser currently accepts only `XY_DIRECTIONS`. The workspace picker renders one projected XY square; placement and region hits intersect a constant-Z plane, sketch outlines assume XY, and sketch-based Extrude uses +Z. New planes must share one coordinate transform across rendering, picking, snapping, and lowering, rather than adding three independent variants of each operation.

## Goals / Non-Goals

**Goals:** Choose XY, XZ, or YZ from Modeling, edit on the chosen plane with existing tools, and extrude the resulting regions along the plane's normal while preserving editable source and stable references.

**Non-goals:** Arbitrary or construction planes, Space-to-face, keeping sketches attached to moving solids, rotated Box placement, cap-based Extrude on XZ/YZ-derived solids, rewriting an upstream solid's dimensions, and snapping the Extrude handle's distance. Existing XY solid-cap operations remain supported.

## Decisions

- **One orthogonal basis per sketch.** Store a world-space origin and a named orientation. Use local (U, V) = (+X, +Y) for XY, (+X, +Z) for XZ, and (+Y, +Z) for YZ. Positive extrusion follows the right-handed U × V normal: +Z, −Y, and +X respectively, independent of which side the camera is on. Keep the existing default XY syntax and allow `plane({ origin: [0,0,0], directions: XZ_DIRECTIONS })` or `YZ_DIRECTIONS` for new world-plane sketches. The same form may carry an offset origin when edited in Code. The viewport creates new sketches at world origin only.
- **Unlabeled projected square picker.** Draw three borderless, dim squares offset slightly from the origin, lying in their own planes instead of facing the camera. Use ray/plane hits bounded by each square; when visible squares overlap, prefer the nearest intersected square. Hover or keyboard focus brightens one square and renders its grid without moving the camera. On pointer leave, restore the normal Modeling grid unless a square still has keyboard focus. Keep accessible names and Enter selection without visible labels. Escape closes the picker without writing Code.
- **Enter explicitly and keep the pose on exit.** Opening Sketch with a selected existing sketch edits its stored plane. Otherwise, recognize an exact face-on view of an axis plane and prepare a new sketch there; use the picker from an oblique view. Do not silently reuse a different sketch on that plane. Sketching uses an orthographic face-on view; hold the Modeling projection setting separately and restore it on exit while retaining the current orientation, framing, and zoom. Do not create a declaration before the first completed drawing.
- **Keep all sketch interactions local.** Reuse the same 2D topology, drawing coordinates, geometry links, adaptive grid step, constraints, and typed dimensions. Intersect pointer rays with the active sketch plane and convert hits to local coordinates. Transform finished curves, drafts, snap markers, region fills, and hit depth back to world coordinates. Use the same origin and axes for the displayed sketch grid and its snaps. The positive XYZ markers remain world-space. A non-XY sketch does not supply a rotated base to the existing Box tool.
- **Lower the profile once in its own coordinates.** Lower the local drawing or resolved region to the existing 2D profile, extrude along local +Z, then transform the result into world space. This preserves holes, multiple selected regions, and the same geometry-linked boundaries. Use the plane normal for the viewport arrow; the distance field still works in a face-on view when the arrow has no useful screen length. Extruding a sketch region continues to default to New Body. Keep box-face and XY sketch-cap references distinct from this general sketch-region operation.

## Risks / Trade-offs

- A mismatched XZ sign could preview a solid on one side and build it on the other. Assert the right-handed axes and world-space bounds for all three orientations with asymmetric profiles.
- Grid rendering on an offset plane could appear correct at the origin yet miss the pointer elsewhere. Share the basis with picking and test grid steps, geometry links, and local origin snapping on a translated sketch.
- Floor and wall squares can overlap or become edge-on as the camera moves. Test nearest projected hits and retain the keyboard choice.
- New non-XY outlines could regress box and cap commands that previously assumed all sketches were XY. Keep their compatibility checks explicit and run the existing workflows, including the XY SKÅDIS example.
