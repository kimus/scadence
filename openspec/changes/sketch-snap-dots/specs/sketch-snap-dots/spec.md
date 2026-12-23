## ADDED Requirements

### Requirement: Distinct active-sketch snap markers

With Snap on, the viewport SHALL draw markers for endpoints and corners, midpoints, centers, and intersections of supported drawings in the active visible sketch. Each type SHALL have a distinct shape: hollow circle, square, filled dot, and cross respectively. Markers SHALL remain small at different zoom levels and SHALL NOT intercept region selection outside Line placement. Open paths SHALL still have no fill.

#### Scenario: Read snap kinds on an overlapping sketch
- **WHEN** a visible active sketch has overlapping closed drawings and an attached open path
- **THEN** the user can distinguish the available snap points while still directly clicking an enclosed area to select it

### Requirement: Place Line endpoints using the displayed snap

While placing a Line with Snap on, the viewport SHALL highlight the candidate under the pointer and show its snap kind. Clicking SHALL place the endpoint at the candidate. Otherwise the existing curve and free placement SHALL remain available. Endpoints, midpoints, drawing or arc centers, and uniquely determined curve intersections SHALL persist as geometry-linked references to earlier drawings in the sketch. If multiple crossings exist for the same pair, the tool SHALL identify the snap as fixed and persist its coordinate. A missing or ambiguous saved reference SHALL produce a diagnostic rather than attach to a different point.

#### Scenario: Snap a midpoint or center and resize
- **WHEN** the user places a line between displayed midpoint and center markers and then edits the referenced drawings
- **THEN** both endpoints follow their original references, including after saving and reopening

#### Scenario: Snap at a unique intersection
- **WHEN** the user chooses the cross for a curve pair with one crossing
- **THEN** the coordinate is linked to both curves and follows compatible edits

#### Scenario: A link loses its unique intersection
- **WHEN** an edit removes the selected crossing or makes its saved curve pair ambiguous
- **THEN** the sketch reports the invalid reference instead of reconnecting the line to another point

### Requirement: Toggle sketch snapping from the viewport

A magnet icon in the viewport toolbar SHALL toggle sketch snapping and indicate whether it is on. Snap SHALL be on by default for newly opened model tabs. Snap off SHALL hide markers and hover feedback and disable both marker and curve snapping during Line placement. Toggling SHALL leave the camera, grid, source, and previously committed endpoints unchanged.

#### Scenario: Temporarily place a line without snapping
- **WHEN** a user turns off the magnet during Line placement
- **THEN** the markers disappear, the next endpoint uses free placement, and any already placed endpoint retains its link

#### Scenario: Turn snapping back on
- **WHEN** a user turns the magnet on again
- **THEN** the active sketch's markers and normal snapping return without changing the model
