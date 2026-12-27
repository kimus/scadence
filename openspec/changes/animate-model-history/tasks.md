## 1. Command-line entry points

- [x] 1.1 Route a positional `.scadence` path through the desktop's normal open-and-preview path. Cover relative paths and open failures, and verify that bare launch and existing Rune tooling still work.
- [x] 1.2 Parse `animate <file.scadence> --output <movie.mp4>` separately from desktop launch. Validate arguments and load one read-only source snapshot with its original path context.

## 2. History replay evaluation

- [x] 2.1 Build the ordered replay steps from authored declarations and History identities. Group multi-result operations into a single step and retain references, resolved dimensions, and authored expressions.
- [x] 2.2 Evaluate exact committed states through the existing evaluator at explicit history boundaries. Test that later operations do not consume earlier bodies prematurely and that the full result matches the normal preview and saved visibility.
- [x] 2.3 Carry the first failing step's diagnostic into replay results. Reuse committed geometry across frames and release it when no longer needed.

## 3. Replay presentation

- [x] 3.1 Drive an isolated session of the normal UI on a fixed frame clock. Show Items, History, and relevant tool controls without the Project panel; advance History only at commits and hold briefly on ready results.
- [x] 3.2 Draw sketches progressively face-on and move into angled perspective for solid tools without reframing every operation. Show sketch and extrusion dimensions through the usual viewport controls, settling on exact values and showing saved expressions where applicable. Show an authored Box at its exact dimensions without creating Box controls or duplicating dimensions in History.
- [x] 3.3 Reveal patterns in whole copies with count and spacing visible. Show the cutter before the actual subtraction result, and show exact before-and-after results with an operation label for valid steps without custom animation.
- [x] 3.4 Restore the normal final geometry and saved visibility, fit the full part, play a short perspective orbit, and return to the fitted default perspective for the final hold.

## 4. Capture and desktop export

- [x] 4.1 Verify the pinned Rune host's capture entry point. Wire MP4 recording and `animate` to the isolated replay session; use a worker of the same executable if the capture cannot run without blocking the desktop.
- [x] 4.2 Check encoder availability and publish the MP4 only after a successful recording. Clean up temporary outputs on failure or cancellation, refuse silent replacement, protect the source path, and return a nonzero CLI status on failure.
- [x] 4.3 Add **File → Export Build Movie…** for active native documents with modeling history. Use the same recorder and defaults with a snapshot of the active buffer, including valid unsaved changes; preserve the live document, camera, selection, and undo state. Require explicit confirmation before replacing an existing movie.

## 5. Acceptance tests and documentation

- [x] 5.1 Add and exercise `examples/pegboard-movie.scadence` with both entry points. Verify a playable MP4, the authored sketch-to-chamfer sequence, readable 200 × 200 mm and 4 mm tool dimensions, the two patterns and cuts, all 50 final openings, restored visibility, and final camera return. Keep the original finished pegboard as a regression fixture for direct Box and fillet replay.
- [x] 5.2 Cover desktop eligibility, unsaved-buffer isolation, evaluation and encoder failures, and pre-existing outputs. Verify no partial MP4 is published, the source is unchanged, and an existing destination survives a failed recording.
- [x] 5.3 Document positional opening, the `animate` command, the desktop menu, and encoder requirements. Keep the existing Python replay documented as a regression fixture.
