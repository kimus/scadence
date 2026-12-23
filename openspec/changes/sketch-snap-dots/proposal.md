## Why

Scadence can snap a line to the active sketch, but there is no visible cue for where to click or what kind of point was found. Distinct markers make it easy to place geometry at endpoints, midpoints, centers, and crossings without losing direct access to filled sketch regions.

## What Changes

- Draw different marks on the active sketch: hollow blue circles for endpoints and corners, small pink squares for midpoints, filled blue circles for centers, and crosses for intersections.
- Add a magnet toggle in the viewport toolbar, on by default. Turning it off hides snap markers and uses free placement without changing existing links.
- While placing a Line, highlight and name the snap under the cursor. Clicking uses that exact point. Preserve ordinary edge and free placement when no marker is in range.
- Keep endpoint and midpoint links in the existing source form. Add source-linked centers and unique curve intersections so they can follow upstream sketch edits.
- Keep sketch-face picking unchanged. Markers do not make an open path into a filled region or take over clicks outside Line placement.

## Capabilities

### New Capabilities

- `sketch-snap-dots`: Typed viewport markers and source-backed snaps for active sketch geometry.

### Modified Capabilities

None.

## Impact

Touches sketch geometry evaluation, Line endpoint parsing, and the viewport overlay and placement workflow. Uses existing rectangle, rounded rectangle, slot, and line drawings. No new shape tools, automatic constraints, solid-edge snapping, or changes to units or grid settings.
