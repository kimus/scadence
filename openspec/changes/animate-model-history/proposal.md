## Why

Scadence stores editable modeling history, but recording a build currently requires a Python UI replay tied to one model and its screen coordinates. Native desktop and CLI export can turn supported models into timelapses without changing the model or requiring a hand-authored script.

## What Changes

- Add `scadence animate <file.scadence> --output <movie.mp4>` to export a movie from the file's saved modeling history. Read the source in place without rewriting it or creating a second model file.
- Add **File → Export Build Movie…** for the active `.scadence` document when it has modeling history. Let the user choose the MP4 destination without modifying the active document. Keep it separate from geometry export and share the recorder, playback behavior, and defaults with the CLI.
- Make `scadence <file.scadence>` open that file in the normal desktop UI. Keep bare `scadence` as the normal launch command.
- Record the normal Scadence UI with the Project panel hidden. Advance History as steps commit and use the normal sketch and solid tool controls to show dimensions, including saved expressions where applicable.
- Use face-on views for sketching and angled perspective for solid tools. Use timelapse pacing with short holds so committed geometry and dimensions are readable. Animate sketches, sizing and extrusion, patterns, and cuts; give other valid operations an exact before-and-after presentation when a custom animation is unavailable. Report evaluation failures rather than presenting a partial movie as finished.
- End with the exact finished geometry and saved item visibility, fit the full part, make a short orbit, and return to the default perspective view for the final hold.
- Use a separate sketch-based `examples/pegboard-movie.scadence` as the movie acceptance example. Show the 200 × 200 mm rounded rectangle, 4 mm extrusion, staggered slot patterns, cuts, and a top-rim chamfer. Keep `examples/pegboard-finished.scadence` unchanged as a regression check that the recorder follows the saved Box, fillet, and chamfers instead of inventing a sketch or Box sizing controls.

## Capabilities

### New Capabilities

- `model-history-movie`: Read-only desktop and CLI export of a modeling timelapse through the native Scadence UI.
- `command-line-open`: Open a `.scadence` document passed as the desktop application's positional argument.

### Modified Capabilities

None.

## Impact

- Scadence desktop startup, File menu, and CLI argument handling, plus shared modeling history evaluation, viewport and tool presentation, and video capture.
- Desktop and CLI documentation and regression coverage for opening a positional file and exporting the finished pegboard movie from both entry points. The existing Python demo remains a scripted UI check, not the public export interface.
