## ADDED Requirements

### Requirement: Enter and leave the XY Sketch workspace

Visual-model tabs SHALL start in Modeling with Sketch and Solids toolbar entries. Solids SHALL expose Box and SHALL preserve contextual operations. Sketch SHALL open an explicitly selected existing XY or offset-XY sketch and otherwise prepare a new XY sketch. An exact face-on XY view SHALL enter directly; an oblique view SHALL ask for explicit confirmation of the XY plane. Confirming a plane SHALL face it orthographically. Entering, choosing a plane, and exiting without a committed drawing SHALL NOT change source.

#### Scenario: Start from an oblique view
- **WHEN** a user clicks Sketch from an oblique Modeling view and chooses XY
- **THEN** the view faces XY, the Sketch toolbar appears, and the source remains unchanged

#### Scenario: Edit an existing offset sketch
- **WHEN** a user clicks an existing visible sketch in Items, including while editing a different sketch
- **THEN** editing switches to the clicked sketch and its stored plane without changing source

#### Scenario: Select a region without entering sketch editing
- **WHEN** a user selects a region while Modeling
- **THEN** its sketch is highlighted in Items, and the region stays selected for Extrude

### Requirement: Draw lines and exact centered rectangles

The Sketch toolbar SHALL offer Exit Sketching, Line, and Center Rectangle. L and R SHALL arm their tools while the viewport is focused and SHALL NOT intercept normal text input. The armed button SHALL have a white background and dark icon; Center SHALL be shown below Rectangle. During placement, the viewport SHALL use a white crosshair and a non-blocking top-center hint with the next action. A centered rectangle SHALL be defined by an explicit center and extents; the UI SHALL show live dimensions and allow positive finite width and height to be entered before committing. A committed rectangle SHALL leave Rectangle armed. A committed Line segment SHALL start the next segment from its linked endpoint without requiring a second pick of that endpoint.

#### Scenario: Commit the first rectangle without opening Code
- **WHEN** a user presses R, picks a center, enters width and height, and presses Return
- **THEN** the exact rectangle and its sketch are created in a single undoable source edit

#### Scenario: Continue or end a Line chain
- **WHEN** a user presses L, places a first segment, then clicks a third point
- **THEN** the second segment starts from a reference to the first segment's end, and each segment is separately undoable
- **AND** pressing Escape ends the chain without deleting its segments or disarming Line

### Requirement: Change sketch presentation when switching workspaces

While sketching, the active sketch SHALL show blue finished curves with no enclosed-region fill and SHALL show the active placement draft in orange. With Snap on, the sketch SHALL show its existing typed snap markers and a distinct green local-origin snap, even before the first drawing. Snap off SHALL disable markers and snapping without changing existing linked points.

Exit Sketching SHALL keep committed geometry and the current view. Escape SHALL discard an unfinished gesture first and otherwise exit Sketching. After exit, editable snap dots SHALL disappear, closed regions SHALL regain their blue fill and direct selection, and open paths SHALL remain unfilled.

#### Scenario: Snap the first point to the origin
- **WHEN** a user starts a new XY sketch and moves an armed drawing tool near its local origin with Snap on
- **THEN** the origin is available as an exact snap even though no sketch statement has been written

#### Scenario: Return to Modeling and extrude the rectangle
- **WHEN** a user exits Sketching after completing a rectangle and clicks inside it
- **THEN** the camera stays put, the editable dots are gone, and the filled region is selected and offers Extrude without opening Code

#### Scenario: Escape does not discard finished work
- **WHEN** a user has committed one drawing and presses Escape during a later unfinished drawing
- **THEN** only the unfinished drawing is canceled, and another Escape exits while retaining the committed drawing
