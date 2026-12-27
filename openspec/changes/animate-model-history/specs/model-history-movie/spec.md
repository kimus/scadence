## ADDED Requirements

### Requirement: Export a build movie from the CLI or desktop

Scadence SHALL export an MP4 of the model's authored construction history through `scadence animate <file.scadence> --output <movie.mp4>` and **File → Export Build Movie…** for an active native document with modeling history. Both entry points SHALL use the same presentation and playback defaults. The export SHALL NOT write back to the source or create a second model document.

#### Scenario: Export from the CLI

- **WHEN** a user runs `scadence animate examples/pegboard-movie.scadence --output pegboard.mp4` with a valid destination and encoder
- **THEN** Scadence writes a playable build movie to `pegboard.mp4` without opening an editable desktop window, modifying the source, or writing a new model file

#### Scenario: Export the active document from the desktop

- **WHEN** a user chooses **File → Export Build Movie…** for the active native document and selects an MP4 destination
- **THEN** Scadence records the current document contents, including valid unsaved changes, without saving them or changing the active document, selection, camera, or undo history

#### Scenario: A document has no modeling history

- **WHEN** the active document is a plain OpenSCAD file or a native document without modeling steps
- **THEN** the desktop does not offer a runnable build-movie export for that document

### Requirement: Present authored history in the normal Scadence UI

The movie SHALL show the normal Scadence viewport, Items, History, and relevant tool controls with the Project panel hidden. Playback SHALL show authored operations in order, advance History as results commit, and use timelapse pacing with short holds on committed results. Playback SHALL explain the saved operations rather than inventing earlier sketches, edits, or click sequences.

#### Scenario: Replay the sketch-based pegboard in order

- **WHEN** Scadence exports `examples/pegboard-movie.scadence`
- **THEN** it starts with the authored 200 × 200 mm rounded rectangle and 4 mm extrusion, then shows the slot sketches, extrusions, staggered patterns, subtractions, and the top-rim chamfer in authored order

#### Scenario: Replay an authored Box

- **WHEN** Scadence replays a direct Box operation, as in `examples/pegboard-finished.scadence`
- **THEN** it shows the authored box in perspective without substituting a sketch, opening History dimension fields, or inventing live Box sizing controls

#### Scenario: Switch between sketch and solid tools

- **WHEN** a replay moves from a sketch to a solid operation
- **THEN** the sketch is drawn face-on to its plane and the view transitions to angled perspective before showing the solid tool
- **AND** framing remains steady within related steps so changes to the part are visible

#### Scenario: Show dimensions and tool effects

- **WHEN** replay draws a sketch or extrudes a profile
- **THEN** it shows the evolving shape and the usual viewport dimension controls, settling on the exact authored values as the step commits without duplicating them in History
- **AND** an expression-driven field displays the authored expression while the geometry reflects its evaluated value

#### Scenario: Explain patterning and subtraction

- **WHEN** replay applies a linear pattern and then uses its result as a cutter
- **THEN** it reveals whole copies with their saved count and spacing visible
- **AND** it shows where the cutter acts before revealing the actual subtraction result, even if the cutter is hidden in the final model

#### Scenario: A valid operation has no custom animation

- **WHEN** an authored step has no dedicated animation
- **THEN** playback identifies the operation and shows its exact before-and-after states instead of skipping the step

### Requirement: Finish at the normal model result

The closing shot SHALL show the finished geometry and saved item visibility as in the normal preview. It SHALL fit the whole model, make a short perspective orbit, return to the fitted default perspective orientation, and hold there.

#### Scenario: End on the finished pegboard

- **WHEN** the pegboard replay reaches its final shot
- **THEN** the visible result matches the normally opened finished pegboard, including its 50 openings and top-rim chamfer, without exposing hidden cutters or sketches
- **AND** the shot ends with the whole part in view at the default perspective orientation after the orbit

### Requirement: Do not publish incomplete movies

Scadence SHALL report export failures and SHALL publish the destination only after recording succeeds. It SHALL NOT overwrite an existing destination silently or replace the source, and SHALL NOT leave a partial movie at the requested destination.

#### Scenario: A modeling step fails to evaluate

- **WHEN** replay encounters a modeling evaluation error
- **THEN** Scadence reports the error and identifies the failing History step when available, and no new movie is published
- **AND** a CLI export returns a nonzero exit status

#### Scenario: Encoding is unavailable or fails

- **WHEN** the required encoder is unavailable or recording fails
- **THEN** Scadence reports the recording error and does not create or replace the requested destination

#### Scenario: A destination already exists

- **WHEN** the requested output path already exists
- **THEN** the CLI refuses to overwrite it, and the desktop replaces it only with explicit confirmation and a successfully recorded movie
- **AND** neither entry point can replace the source document
