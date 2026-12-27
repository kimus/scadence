## Context

The [proposal](proposal.md) adds geometry conversion to the CLI and desktop. Scadence already evaluates native models and OpenSCAD in-process. Native evaluation returns meshes keyed by body ID; the model separately supplies the current bodies, display names, and saved visibility. The viewport combines those inputs to decide what to show. The existing SCAD lowering is for internal evaluation, not a guarantee of compatibility with stock OpenSCAD.

## Goals / Non-Goals

**Goals:**

- Share one conversion path between `scadence export <input> --output <path>` and **File → Export…**. Support native model export to STL, 3MF, and stock OpenSCAD, and OpenSCAD conversion to a self-contained native imported body.
- Export the visible finished geometry, preserve source files and desktop buffers, and publish only complete outputs. Do not require external conversion programs at runtime.
- Verify the finished pegboard's dimensions and all 50 openings across the supported formats, including after importing the OpenSCAD result back into Scadence.

**Non-Goals:**

- STEP, lossless feature-history round-tripping, or recovery of OpenSCAD parameters and modeling operations as native history.
- Exporting transient viewport state such as selections, draft tool geometry, or the camera. Movie export remains separate.

## Decisions

### Dispatch by format pair and share the converter

Use an explicit table of supported input/output extensions and use the same table to populate the desktop format chooser. The CLI loads a source snapshot with its original path; the desktop passes the active document buffer and original path without saving. For desktop OpenSCAD conversion, include the active Customize overrides so the imported shape reflects what the user sees; the CLI uses the source defaults. Reuse the existing resolver so relative dependencies keep the input directory instead of being resolved against the output directory. Pathless buffers cannot resolve relative file references; surface that error rather than guessing a directory.

Use a headless conversion service with no dependencies on UI state, GPU previews, or dialog APIs. The desktop runs it off the UI thread and reports its completion or failure without changing the open document. This avoids separate CLI and menu implementations and avoids exporting a stale preview while evaluation is still running.

### Extract visible finished bodies once

For native input, evaluate the complete source and join the resulting body meshes to the parsed model's current, visible items by stable body ID. Keep the display name and mesh for each exported body in deterministic model order. Do not serialize the renderer's combined preview mesh: it can contain hidden cutters as well as visible bodies. Fail on evaluation errors or unresolved history steps rather than exporting a partial model. Report an empty visible result explicitly instead of creating an empty print file.

Normalize the mesh for exchange once: validate finite coordinates, indices, and triangle counts; weld exactly identical positions within each body to obtain indexed vertices; keep triangle winding explicit for each output format. Do not weld separate bodies together, remesh them, or implicitly Boolean-union them for print formats. Positions remain in millimeters.

### Keep the format writers in-process

- **STL:** Write binary STL with one triangle stream containing the selected bodies. Derive facet normals from the output triangles. STL stores neither units nor body identity; document that the numeric coordinates are millimeters.
- **3MF:** Write a minimal 3MF Core ZIP package with the required model part, content types, relationships, and build items. Use one mesh object and build item per visible body, preserve names with XML escaping, and set the model unit to millimeter. Use an existing Rust ZIP writer rather than implementing a container or launching a zip command.
- **OpenSCAD:** Emit standalone stock OpenSCAD `polyhedron` calls from the same indexed meshes, with the point precision and face winding stock OpenSCAD expects. This is intentionally a geometry export, not a translation of editable history. Reusing the internal lowering as-is would tie the result to implementation details and could produce code that renders differently in stock OpenSCAD. Use stock OpenSCAD to check interoperability in tests, not in the exporter.

### Embed imported geometry as an explicit native body

For OpenSCAD input, evaluate with the existing in-process engine and use its actual solid output. Save a native declaration containing indexed triangle data inline rather than a path to the source, a sidecar STL, or generated surrogate features. Give it a stable body ID and show it as imported geometry in Items and the viewport. Make the parser validate bounds and shape before constructing a mesh; use the current mesh limits and add an early payload-size bound. Where an operation requires analytic face or sketch history that the mesh does not have, do not offer it as though the import had that history. Report that the conversion imported geometry, not editable feature history.

### Protect source and destination on both paths

Reject a destination that aliases the input, including through symlinks or hard links. The CLI refuses existing destinations by default; the desktop requires explicit replacement confirmation. Stage output in a temporary file beside the requested destination, finish the format writer, then publish with an atomic no-clobber operation or an explicitly approved atomic replacement. Clean up the staging file on failure. Reuse existing atomic-save primitives where they fit; a text-only save helper must not force STL or 3MF through a string. Never delete an existing destination before conversion succeeds.

## Risks / Trade-offs

- An evaluator can return partial results or the UI can still display an old mesh → Evaluate the requested snapshot and surface errors before publishing.
- Mesh-based `.scad` exports are larger and do not retain parameters → Document that they trade editability for standalone compatibility. Compare bounds, occupied geometry, and the 50 openings in stock OpenSCAD, rather than expecting identical triangulation after it re-renders the file.
- Overlapping bodies or unusual mesh topology can be interpreted differently by slicers → Preserve the selected bodies without baking an undocumented Boolean; validate and report invalid geometry rather than silently repairing it.
- Embedded meshes and ZIP entries can be large → Check sizes and counts before allocation and stream output where the format allows it. Escape model names in 3MF rather than treating them as XML markup.

## Migration Plan

Land the shared conversion path and file-safety tests first, then the print writers and CLI/UI entry points, followed by stock OpenSCAD output and native mesh import. Existing documents do not need migration. Older versions will not understand the new imported-body declaration; ordinary native documents remain unaffected. Existing output files are not changed by installing, upgrading, or reverting the exporter.

## Open Questions

- Choose the minimal ZIP crate and compression features after checking dependency and release license impact. The 3MF package contents and behavior do not depend on that choice.
