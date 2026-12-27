## Context

The [proposal](proposal.md) adds a native movie export and positional file opening. The pegboard Python replay already proves Rune can record Scadence's real UI to MP4, but it drives one document with timed clicks and viewport coordinates. The `.scadence` parser records declaration spans, sketch drawings, feature arguments, and model references. History and the normal preview use that model; `render_model_with_history` currently captures selected geometry for editing treatments, not a complete replay timeline.

## Goals / Non-Goals

**Goals:**

- Use one native recorder for `scadence animate <file.scadence> --output <movie.mp4>` and **File → Export Build Movie…**. Do not edit the source or the active document.
- Show a readable timelapse in the normal Scadence UI, with History, tool controls, and Items, but without the Project panel. End at the same model geometry and visibility as the normal preview.
- Make `scadence <file.scadence>` open that file normally while preserving bare launch and existing Rune tooling invocations.

**Non-Goals:**

- Recover the author's original clicks, typing, undo history, or earlier versions of dimensions.
- Add pacing controls, camera presets, a new model format, or geometry export. Do not replace the Python UI regression fixture with the movie exporter.

## Decisions

### Keep file opening and movie export separate at startup

Recognize the `animate` subcommand and the positional `.scadence` path explicitly. Route a positional path through the same tab opening and preview refresh path as **File → Open File…**, including normal path and error handling. Leave Rune tooling flags with Rune rather than guessing that a flag's value is a document path. The animate subcommand validates and loads a document for capture; it does not open an editable desktop window. This avoids separate CLI conventions or a second app binary for ordinary use.

### Build a replay plan from semantic modeling steps

Derive document order from parser declaration spans using the same operation identities shown in History. Treat one declaration with multiple results (such as Split) as one step. Parameters and `view` metadata are inputs to evaluation, not construction steps. Keep stable IDs, expression text, evaluated dimensions, and dependency references available to the presenter. Use the original document's directory for any path resolution.

Evaluate committed states at history boundaries through the existing model evaluator. Make the active feature range explicit and derive current bodies and sketch consumption from that range; a later Boolean must not consume an earlier body before the Boolean runs. Use exact committed results for the start and end of a tool animation. Prefer an explicit history boundary over slicing or regenerating the source for every frame: slicing alone can drop parameter or view metadata and bypass the normal dependency and visibility rules. The first implementation can evaluate each boundary once and reuse meshes over frame holds; it does not need a full persistent history cache. Evaluate the final state with the full model and original `view` metadata, rather than relying on a succession of preview effects to reproduce it.

### Present replay in an isolated instance of the normal UI

Take an immutable snapshot when recording starts: on the CLI read the file once; in the menu use the active document buffer and its path context, so valid unsaved edits can be recorded without saving them. Feed a dedicated replay session into the normal viewport, History, Items, and tool controls. Keep the Project panel hidden and don't send edit transactions or synthetic clicks to the user's live tab. The menu starts a separate capture session so the live window's selection, camera, undo stack, and document stay unchanged. Reuse Rune's frame/video capture rather than recording the desktop or building a second viewport renderer; verify whether the pinned host supports starting it in-process without blocking the live window. If not, use an isolated worker of the same executable with the captured document snapshot and original path context.

Drive playback on a fixed frame clock. A short hold starts when a committed result is actually ready, not while the UI is still showing an old mesh. Use the sketch's own plane for face-on drawing, ease into angled perspective for solid tools, and keep framing steady across related operations. Draw sketch contours progressively, then set the exact authored dimensions in the usual fields. Use a transient drag-like preview for extrusion followed by the exact authored distance; show the saved expression in dimension fields where applicable. Do not duplicate those controls in History. The normal Box placement tool lacks live sizing fields, so show the authored Box result without inventing fields or opening History to edit it. Reveal patterns in whole copies, and show subtraction with a ghosted cutter followed by the real cut. These are presentation states, not edits or independent CAD evaluations at every frame. For operations without custom choreography, highlight what's affected where available and show the exact before and after without implying a different operation. Temporarily reveal operands when they explain a step, then restore saved visibility. Finish with a fitted perspective orbit that returns to the fitted default orientation, followed by a final hold.

### Publish only a completed movie

Check for encoder availability and validate the document before publishing. Report the first failing modeling step using its History identity when available; the desktop reports through its UI and the CLI returns a failing exit status. Encode to a temporary output beside the destination, clean it up on failure or cancellation, and publish only on success. Never write back to the source; do not silently replace an existing destination (the UI can confirm replacement explicitly). The same export path should handle failures for both entry points.

## Risks / Trade-offs

- Prefix evaluation can be expensive for long histories → Evaluate once per commit, reuse the geometry across frames, and release states after they are no longer needed. Keep per-frame work to presentation unless a tool genuinely requires a new preview.
- Preview interpolation can be misleading on topology changes or invalid at a zero dimension → Use existing tool previews where valid and exact boundary geometry otherwise; avoid interpolating meshes across incompatible topologies.
- Playback can differ from the live preview if it accidentally inherits transient visibility or fits from prior frames → Reset to the full evaluation and saved item visibility for the final shot; compare final replay bodies with the normal preview in a regression test.
- Capture could regress developer tooling or the normal open flow → Exercise bare launch, positional open, existing Rune scripted capture, and both movie entry points. Use `examples/pegboard-movie.scadence` to check the authored sketch-to-chamfer sequence, on-screen sketch and extrusion dimensions, 50 openings, source preservation, and final camera return. Keep `examples/pegboard-finished.scadence` as a regression check for Box and fillet replay.

## Migration Plan

No model migration or persistent setting is required. Add positional opening and replay capture alongside the existing launch and scripted capture paths. The change can be reverted without altering existing `.scadence` files or previously exported MP4s.

## Open Questions

- Confirm the pinned Rune host's supported capture boundary for menu-triggered exports before choosing in-process capture or the isolated worker. Both must produce the same replay and keep the live document untouched.
