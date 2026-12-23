## Context

The macOS shell already embeds an editable Rune Kit `CodeEditor`; it starts with a sample, has no file lifecycle, and shows a preview placeholder. The `openscad` crate wraps `Command` for version and render calls, and `viewport` defines a mesh but does not decode or draw one.

## Goals / Non-Goals

Prove a single saved-file edit → OpenSCAD → interactive STL preview workflow. Do not add a virtual filesystem, automatic render scheduling, multi-file workspace, or an embedded OpenSCAD engine.

## Decisions

1. **Keep one document.** Track the opened path, dirty state, and latest successful save revision alongside the existing editor model. Save only to that path and report I/O errors; switching from a dirty document must not silently discard its edits. Render requires an open, clean document, so what is compiled is unambiguous. An unsaved-buffer overlay would add path semantics we do not need yet.
2. **Use a verified external CLI.** Check an explicit executable override (`OPENSCAD_BIN`) before normal executable discovery. Probe `--version`; report an unusable executable so the user can correct it. Invoke the CLI directly with the original absolute source path, its parent as working directory, and an isolated temporary output path. Request binary STL via the CLI's export-format option once validated. Do not copy the source to a render scratch directory: relative includes and local assets must resolve from the project.
3. **Run one background job.** Disable another render while one is running. Associate the job with the opened file and requested save revision; discard results for a different file or superseded save. Capture compiler output, reject missing, empty, or invalid meshes, and clean up temporary output on success and failure. On a failure leave the prior mesh for the same document marked stale. Switching documents clears the old preview.
4. **Prove custom rendering early.** First draw a known triangle in the aligned Rune compositor. Then decode bounded binary STL into the existing mesh representation, upload on successful results, and provide orbit, zoom, and fit. Keep file parsing and mesh data independent of Rune. STL is sufficient for geometry but not color or material fidelity.

## File workflow verification

A single Rune `TextEdit` tracks dirty state by content revision. Open is blocked while dirty; Save or the explicit Discard edits action resolves it. Save writes a temporary sibling before replacing the target and marks the buffer clean only on success. A headless Rune run exercised the native-picker callback with a temporary `.scad` path containing a space and non-ASCII text, verified successful save to disk, and checked that a read-only file remains unchanged with edits still in the buffer. Unit tests cover the same state transitions. The native picker was not opened interactively for this test.

## Render and model acceptance

A realtime Rune script verified a controlled relative `include`, and a slower CLI wrapper verified that an in-flight result cannot replace the preview after switching files or saving a newer revision. STL tests cover valid geometry, empty and truncated input, excessive counts, and non-finite coordinates. The worker limits output to one million facets. The viewport uploads a successful mesh once, draws it into a 768 × 768 color/depth target, and composites it into Rune's preview pane. With a cube, scripted drag and scroll changed the model pixels, Fit restored zoom, a syntax error left the previous image unchanged, and opening another file removed it.

The macOS end-to-end run used OpenSCAD `2026.12.19` and temporary copies of `IKEA_SKADIS_Light_parametric.scad`. No external file references were found. Changing only `holes_x` from `5` to `6` increased the STL from 28,986 to 34,178 triangles and its width from 200 to 240 mm. Rune's scripted Open → Render → Edit → Save → Render flow showed the new geometry; a following syntax error showed compiler output and preserved the edited model's rendered pixels exactly. A before/after SHA-256 comparison confirmed the original source was unchanged. Reproduce with `OPENSCAD_BIN=/path/to/OpenSCAD just dev`, a disposable copy of the model, and the same edit. Native dialogs and GPU behavior outside the scripted macOS path were not exercised.

## Risks / Trade-offs

- **CLI cannot launch on the test Mac** → the current PATH entry targets an Intel-only OpenSCAD 2021.01 build and returns `Bad CPU type in executable` on this Apple Silicon session. The apply check reproduced this failure; Homebrew's stable cask still points to 2021.01. The [official downloads page](https://openscad.org/downloads.html) lists a universal macOS snapshot (`2026.12.19` at the time of the check) as a native alternative. The approved probe verified the official `OpenSCAD-2026.12.19.dmg` SHA-256, mounted it read-only, and confirmed the app executable contains an arm64 slice. Invoking `OpenSCAD --export-format binstl -o cube.stl cube.scad` on `cube([10, 20, 5]);` yielded a binary STL with 12 triangles, 684 bytes, and exact bounds `[0, 0, 0]` to `[10, 20, 5]`. The probe was detached and deleted afterward; the existing PATH installation was not replaced. Later real-model tests need a usable executable path again.
- **Renderer takes time or fails** → keep the UI responsive and retain the prior valid preview for the same document. No live-render cancellation is necessary for this one-job workflow.
- **Editing or rendering the supplied model could overwrite the original** → use only a temporary test copy, with any needed relative dependencies arranged alongside it. Also exercise relative `include` semantics with a controlled independent fixture.
- **Rune compositor** → verified the custom WGSL draw on macOS using the pinned `rune-gpu` and a Rune effect slot. `just snap target/preview-triangle.png` produced a 2560 × 1600 snapshot; sampled green pixels formed a triangle entirely inside the preview pane. This validates the GPU hook, not STL upload or camera behavior.
