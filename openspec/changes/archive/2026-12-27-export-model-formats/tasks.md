## 1. Shared conversion and output safety

- [x] 1.1 Define the supported extension pairs and a headless conversion request carrying the source snapshot, original path, destination, and optional OpenSCAD parameter overrides. Return a supported-pairs diagnostic for unsupported conversions.
- [x] 1.2 Implement staged output and atomic publication shared by all conversions. Reject output paths that alias the input, including symlinks and hard links; support no-clobber by default and explicitly approved replacement.
- [x] 1.3 Test staging cleanup, no-clobber behavior, alias rejection even with replacement enabled, and preservation of an existing destination when conversion, writing, or finalization fails.
- [x] 1.4 Evaluate native snapshots and collect only current visible finished bodies by stable ID, in model order. Test that hidden cutters, consumed bodies, sketches, and draft geometry are excluded, and that evaluation failures or no visible solids produce an error.
- [x] 1.5 Validate and normalize exchange meshes: finite positions, valid indices and triangle counts, per-body indexing, and explicit winding. Test that normalization does not merge separate bodies or change their coordinates.

## 2. Print format writers

- [x] 2.1 Write binary STL with derived facet normals and millimeter coordinates. Verify the header, triangle count, and positions for multiple bodies without unioning them.
- [x] 2.2 Select a Rust ZIP writer compatible with the project's release license checks. Write the required 3MF Core package parts, millimeter model units, and one named mesh object and build item per visible body. Verify that names are escaped and separate objects survive in the package.

## 3. OpenSCAD output

- [x] 3.1 Write standalone stock OpenSCAD `polyhedron` geometry from the indexed meshes. Check point precision and face winding; do not emit references to the original source or sidecar files.
- [x] 3.2 Render an exported solid in stock OpenSCAD as a compatibility check. Compare the resulting dimensions and occupied geometry rather than requiring identical triangulation.

## 4. OpenSCAD geometry import

- [x] 4.1 Add a native imported-body declaration with embedded indexed triangle data. Validate non-finite coordinates, out-of-bounds indices, and mesh and payload limits before rendering it.
- [x] 4.2 Render the embedded mesh as an imported body in the viewport and Items, with a stable body ID. Verify that the document does not show fabricated construction steps or offer tools requiring missing analytic feature data.
- [x] 4.3 Evaluate OpenSCAD snapshots in-process using the original input directory and supplied parameter overrides, then encode the resulting solid as the native imported body. Cover relative dependencies, missing dependencies, invalid input, and empty or invalid meshes.

## 5. CLI and desktop entry points

- [x] 5.1 Add `scadence export <input> --output <path>` without opening an editable window. Use source defaults, report import without editable history, return a nonzero status on failure, and preserve existing launch and movie commands.
- [x] 5.2 Add **File → Export…** with format choices based on the active document type. Convert the active buffer off the UI thread, retain its path context and OpenSCAD Customize overrides, and report success or failure without saving or changing the active document.
- [x] 5.3 Connect desktop replacement confirmation to the shared atomic publication policy. Verify that canceling export or rejecting replacement leaves both input and destination unchanged.

## 6. Acceptance tests and documentation

- [x] 6.1 Exercise CLI and desktop export with `examples/pegboard-finished.scadence`. Verify the 200 × 200 mm footprint, 4 mm thickness, 50 through openings, and absence of hidden cutters in STL, 3MF, and stock OpenSCAD.
- [x] 6.2 Convert the exported pegboard `.scad` to `.scadence`, move the native output alone, and reopen it without the original source or sidecars. Verify shape equivalence and the imported-body presentation; include an OpenSCAD desktop case with unsaved edits and Customize overrides.
- [x] 6.3 Document supported conversion pairs, CLI and desktop workflows, STL and 3MF units, overwrite rules, and the difference between imported geometry and editable history. Document running the stock OpenSCAD compatibility check separately from runtime export.
