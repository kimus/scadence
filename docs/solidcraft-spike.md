# SolidCraft backend

Scadence is a CAD language and a direct-modeling app. `.scadence` stays the editable source of truth; an edit made in Rune updates the same source that the code editor shows. SolidCraft can evaluate models and supply geometry, but a SolidCraft `.sc` file is not a second project file users should have to manage.

## Build and run

Normal Cargo builds link SolidCraft [v0.77.0](https://github.com/tangency-labs/solidcraft/releases/tag/v0.77.0) and use it for `.scadence` previews, modeling drafts, and finished export geometry. Unsupported operations and engine failures are reported without switching engines. `.scad` always uses OpenRSCAD.

```sh
cargo run --locked -p scadence -- examples/plate-and-fixture.scadence
```

Set `SCADENCE_SOLIDCRAFT_NATIVE=0` to use OpenRSCAD for comparison, or build with `--no-default-features` to omit the in-process engine. `SCADENCE_SOLIDCRAFT_CLI=/absolute/path/to/solidcraft-cli` selects the optional command-line preview probe instead. Use a Cargo target directory with ample space, particularly on Apple silicon.

SolidCraft supplies meshes and exact face names. A selection follows a parameter-only rebuild when its name maps to exactly one patch in the same body. Feature edits, ambiguous patches, and switching backend do not carry the selection across.

No environment variable is needed for SolidCraft-only native evaluation. `SCADENCE_SOLIDCRAFT_STRICT=1` still explicitly requires the in-process backend (even in a build without it or when a CLI probe was selected). Rune owns interaction, and Scadence’s sketch solver and scalar evaluator resolve native sketches, Trim/Extend/Delete guards, and replay dimensions.

SolidCraft measures positive-volume overlaps with visible neighbors during extrusion drafts; contact alone is not an overlap. Unclassified pairs are reported as errors. Drafts have a 2 s evaluation budget, and committed previews and exports have 45 s. A timeout cancels the request and reports an error instead of invoking OpenRSCAD.

## Evidence and remaining parity

| Workflow | Verified | Remaining gaps |
| --- | --- | --- |
| Rune and Code | The headless workflow selects the plate's top face, edits thickness in Code, and keeps that exact face selected through the rebuild. It drags the extrusion in the warm session without OpenRSCAD, enters an exact distance, undoes and redoes it, and reselects the face after reopening. The `.scad` export reopens at the new height. | Exact references through topology-changing edits and performance on larger models. |
| Primitives, sketches and constraints | The strict bracket test trims, extends, and deletes auxiliary lines, reopens and resizes, and adds a separate closed region in Code without changing the saved extrusion. A vertical prism test retains its wall reference when another closed region is added and rejects the saved reference when its drawing is renamed. | More expressions and topology-changing edits that affect the referenced region or attached sketches. |
| Boolean, Split and Pattern | The strict geometry corpus covers Subtract and Intersect with offcuts, moving-fixture Split, and parametric SKÅDIS patterns. Rune scripts also exercise multiple targets, cancellation, and keeping removed material on box and angled-prism fixtures. | More reference and topology changes, and stress tests for difficult overlaps and larger patterns. |
| Edge treatments and direct editing | The strict geometry corpus compares box finishes, the finished slotted block and pegboard, and a multi-face box move. Repeated Move Face replays the slotted block's outer chamfer and slot rim on the resized geometry without rewriting the document. | Interactive selection and undo/redo of chained treatments and wider coverage for resizing finished parts. |
| File compatibility | Existing `.scadence` files are not changed by preview. Standalone `.scad` exports from seven examples reopen in OpenRSCAD and round-trip back to native geometry. | `.scad` currently exports evaluated geometry, not editable native history. Readable parametric `.scad` export is a separate improvement. |

## Run the checks

```sh
export SCADENCE_TEST_SOLIDCRAFT=/absolute/path/to/solidcraft-cli
cargo test --locked -p scadence --test solidcraft_compat -- --include-ignored
cargo test --locked -p scadence --test headless_ui solidcraft_preview_keeps -- --ignored
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Embedded meshes can coexist with independent parametric solids and keep their original triangles. The SolidCraft path rejects using a mesh as a feature input or an extrusion overlap it cannot classify. Use the explicit OpenRSCAD override if a project needs those workflows.

```sh
cargo test --locked -p scadence --bin scadence --test headless_ui strict_ -- --ignored --test-threads=1
```

On the Apple silicon unoptimized build, the median of 20 distinct warm plate draft updates per path was 28.7 ms with SolidCraft alone and 29.3 ms with double evaluation. That is not a meaningful speedup on this model, and does not measure GPU or pointer-to-screen latency. To repeat the benchmark:

```sh
cargo test --locked -p scadence --bin scadence direct_plate_draft_matches_double_evaluation -- --ignored --nocapture
```

Optimizing the SolidCore geometry crates in the development profile reduced the median strict SolidCraft STL export time for `examples/pegboard-finished.scadence` from 16.32 s to 2.34 s on Apple silicon (three runs per build). The STLs were byte-identical. This measures a full CLI export with no fallback, not viewport startup or release-build speed.

With the optimized release profile and Rune’s headless tooling enabled (60 fps, `1040×760`), the finished pegboard first appeared at about 1.20 s with the former automatic fallback (OpenRSCAD after the old 900 ms budget), 1.35 s with strict SolidCraft, and by 0.30 s with OpenRSCAD forced. These are viewport measurements after executable warm-up, not cold process launch times. The standard release build’s median strict SolidCraft STL export was 1.22 s versus 0.53 s for the same model stopped just before the 50 slot chamfers, so the final stage and resulting mesh account for about 0.69 s. Its complete STL matched the optimized development STL byte for byte.

SolidCraft’s [performance guide](https://github.com/tangency-labs/solidcraft/blob/v0.77.0/docs/perf.md) documents command profiling and caching unchanged feature evaluations. Scadence now keeps the session when the new command stream starts with the exact previous stream, including its treatment metadata. In a release replay benchmark, adding the final pegboard chamfers took a median 0.53 s with that prefix versus 0.88 s rebuilding it, with identical body and treatment meshes. In a scripted release viewport check, adding the chamfer in Code took 0.74 s of native evaluation with default routing; the previous build fell back to OpenRSCAD. This does not speed up a fresh open without a cached prefix.

A separate release measurement on the finished pegboard timed the board's first mesh after the slot chamfer: the Normal reference mesh took 20.2 ms (17,556 triangles) and the Coarse CPU display mesh took 16.4 ms (9,396 triangles), medians of three fresh sessions per path. Preparing the Normal GPU display plan took 13.2 ms, excluding GPU tessellation and draw. Over these runs the slot chamfer command took about 629 ms and Scadence's separate treatment and picking setup took about 95 ms. Coarsening this mesh saves too little to materially improve cold opens, and it would not replace the exact chamfer calculation. The viewport still uses the Normal reference mesh. Scadence sends all 50 slot rims (200 edges) in one `solid.chamfer` command; the outside rim is a separate command. With automatic fallback removed, three release viewport runs using default routing reported SolidCraft-only evaluation at 1.195–1.229 s.

On the same Apple silicon Mac, SolidCraft 0.77.0 `bench-open --display normal` reopened the uncached `.sc` export and recomputed all 20 features. Median stages (three new processes after warm-up): 1.1 ms to read/parse, 811 ms to evaluate, 22 ms to build meshes, and 16 ms for display preparation. Scadence’s optimized release viewport took 0.3 ms to translate the `.scadence` source, 1,068 ms to replay commands and capture intermediate treatment meshes, 94 ms to extract meshes and face names, and 94 ms for treatment and picking setup. The final slot chamfer took 500 ms as a saved SolidCraft feature versus 626 ms through Scadence’s command path; those scopes differ. These are preparation times, not macOS window-launch or GPU draw times.

Scadence now reads the same stable face names directly from SolidCraft instead of calling `model.faces` (which also computes areas, centroids and surface details). Adjacent treatments reuse the converted viewport mesh when SolidCraft supplies the same mesh allocation. The release pegboard's median native viewport evaluation went from 1.155 s to 1.091 s (three fresh processes per build after warm-up); this timing ends before Rune's picking setup and draw. Tests compare direct face labels with `model.faces` and verify that treatment meshes are unchanged.

Saved `.scadence` files can reuse a local SolidCraft viewport cache. It stores meshes, face names and treatment witnesses in eight bounded slots (24 MiB per entry); it does not change the document or produce sidecar files. Source or build changes invalidate the entry, and unreadable entries are ignored. Drafts, movie replay and all exports still evaluate the source. `SCADENCE_SOLIDCRAFT_STRICT=1` also bypasses this cache for timing the engine. On the finished pegboard the release preview-data time was about 1.10 s on first open, 37 ms on an unchanged reopen, and 1.09 s after editing the plate width (three fresh processes per case after warm-up). These timings end before viewport picking setup and draw.

A follow-up on the finished pegboard separated viewport preparation from the final picking index (three fresh release processes, strict SolidCraft, disk cache bypassed). Median CPU preparation was 88.6 ms across all three bodies; only 6.9 ms was building the final ray-picking indexes. About 13.3 ms built the treatment probes and 30.4 ms attributed treatment faces. That attribution also controls which feature edges are drawn, so it cannot be deferred without changing the first image. No staged publication was added: the split would remove only about 7 ms of CPU work from the first-draw path. These are CPU timings, not measured first-frame or selection-ready latencies.

SolidCraft’s `engine.batch` still executes creation commands one at a time; it does not bulk-evaluate a newly translated timeline. For an already evaluated box/cylinder model whose translated feature commands are unchanged, Scadence now sends changed scalar definitions as one `parameters.change` call. On 36 parameterized boxes in the release build, new values took a median 19.5 ms versus 24.2 ms for a full replay; restoring previously evaluated values took 0.9 ms. Meshes and face names matched cold replay. This path does not speed up a genuinely cold open. A separate pegboard trial turning off the private session’s undo evaluation snapshots showed no measurable cold-open benefit, so that change was not kept.

SolidCraft source is MIT OR Apache-2.0; SolidCore is Apache-2.0. The macOS release package includes upstream code license and notice files, not its branding or UI assets.
