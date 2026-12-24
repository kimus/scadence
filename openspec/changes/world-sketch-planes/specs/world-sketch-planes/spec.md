## ADDED Requirements

### Requirement: Choose a world sketch plane

From an oblique Modeling view, Sketch SHALL present XY, XZ, and YZ as dim, borderless squares aligned to their respective planes at the world origin, without visible labels. Each square SHALL have an accessible name and support keyboard activation. Hover or keyboard focus SHALL brighten that square and preview its grid without changing the camera. Clicking the square or pressing Enter on its keyboard choice SHALL select it. Opening Sketch with an explicitly selected existing sketch SHALL use its stored plane; otherwise a view that is exactly face-on to a world plane SHALL prepare a new sketch on that plane without asking.

#### Scenario: Preview and choose a vertical plane
- **WHEN** a user opens Sketch from an oblique view and points to the XZ square
- **THEN** the square brightens, the grid lies on XZ, and the camera does not move until the user chooses the plane

#### Scenario: Enter from an existing side view
- **WHEN** the current view is exactly face-on to YZ and no existing sketch is selected
- **THEN** opening Sketch prepares a new YZ sketch and does not write source

#### Scenario: Cancel plane selection
- **WHEN** the user presses Escape while choosing a plane
- **THEN** the picker and its grid preview close without changing source, selection, or camera

### Requirement: Draw in local coordinates on XY, XZ, and YZ

The model format SHALL retain existing default and offset XY sketch behavior and SHALL allow XZ and YZ orientations with a world-space origin. Sketching SHALL face the chosen plane orthographically and use its local axes for Line, Center Rectangle, geometry snapping, adaptive grid snapping, and Shift constraints. New sketches SHALL be created at the first committed drawing in one undoable edit, and saving and reopening SHALL retain the chosen plane and drawing references. Exiting SHALL preserve the current view pose and restore the Modeling projection and grid.

#### Scenario: Author an exact rectangle on XZ
- **WHEN** a user chooses XZ, places a rectangle center, and types width and height
- **THEN** the rectangle lies in XZ at those exact local dimensions, and the first edit writes both the XZ plane and drawing

#### Scenario: Edit a translated YZ sketch
- **WHEN** a user reopens a model with a YZ sketch whose origin was offset in Code, selects the sketch, and opens Sketch
- **THEN** its grid and origin snap use the offset origin, and new drawings stay on that plane with their existing snap semantics

### Requirement: Extrude regions perpendicular to their sketch plane

After exiting Sketching, a closed region on any supported world plane SHALL be selectable and offer the existing sketch Extrude flow. The region and its linked boundaries SHALL stay in sketch-local coordinates; the preview and committed solid SHALL follow the positive normal of the stored orientation: +Z for XY, −Y for XZ, and +X for YZ. Positive distance SHALL work from either camera side. The operation SHALL preserve the profile, including holes, and remain editable and undoable without opening Code.

#### Scenario: Extrude a vertical profile
- **WHEN** a user selects a closed XZ region and confirms a 10 mm extrusion
- **THEN** the resulting solid extends 10 mm along −Y and retains the region's XZ footprint

#### Scenario: Rebuild a linked non-XY region
- **WHEN** an earlier dimension changes the size of a YZ region used by Extrude
- **THEN** the solid updates its YZ footprint without changing its +X extrusion direction or breaking valid region references
