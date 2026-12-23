## ADDED Requirements

### Requirement: Show compact keyboard shortcut badges

The Sketch toolbar SHALL show L, R, and Esc in small dimmed keycap badges beside their respective action names, not as bracketed label text. It SHALL retain the white active-tool icon button and the dim Center subtitle beneath Rectangle. The badges SHALL NOT change shortcut scope or intercept text input.

#### Scenario: Arm Center Rectangle from the viewport
- **WHEN** a user presses R with viewport focus in Sketch mode
- **THEN** Rectangle's icon button turns white while its R badge and Center subtitle remain visually secondary

### Requirement: Snap sketch placement to the displayed grid

Line and Center Rectangle pointer placement SHALL snap to the displayed minor sketch grid by default. The grid SHALL be anchored at the sketch's local origin and SHALL adapt its snap step to zoom in millimeters. The toolbar SHALL show the active step and SHALL let the user toggle Grid Snap independently of the geometry magnet. Existing enabled geometry snaps SHALL take priority over grid snapping when compatible with the placement. Typed exact dimensions SHALL NOT be rounded to the grid.

#### Scenario: Zoom changes the next snap step
- **WHEN** a user zooms out far enough for the fine sketch grid spacing to change
- **THEN** the step label and next pointer candidate follow the displayed spacing without changing any point already placed

#### Scenario: Grid and geometry snapping are independent
- **WHEN** Grid Snap is on and the geometry magnet is off
- **THEN** pointer placement still snaps to the displayed grid but does not link to sketch geometry

#### Scenario: A geometric point wins over a nearby grid point
- **WHEN** both snapping modes are on and an eligible linked endpoint is within snap range off-grid
- **THEN** Line uses the exact endpoint and retains its geometry link

#### Scenario: Exact dimensions are independent of zoom
- **WHEN** a user enters a width of 23.5 mm in a Center Rectangle draft while the grid step is 10 mm
- **THEN** the committed width is 23.5 mm

### Requirement: Shift temporarily constrains the drawing

After the first point, Shift SHALL constrain Line to horizontal or vertical on the active sketch's local axes and SHALL constrain pointer placement of Center Rectangle to a square. The constraint SHALL be shown in the live draft and lifted on release. Incompatible geometry targets SHALL NOT override it. Grid Snapping under Shift SHALL quantize only the free distance without changing the original pick. The committed drawing SHALL use the previewed placement without introducing new constraint syntax, and explicitly entered dimensions SHALL remain exact.

#### Scenario: Constrain a line from an off-grid endpoint
- **WHEN** a Line starts from an off-grid endpoint and the user holds Shift while pointing mostly horizontally
- **THEN** the second point shares the first point's local Y coordinate and only the horizontal distance snaps

#### Scenario: Temporarily preview a square
- **WHEN** a user has placed a Center Rectangle's center and holds Shift while moving diagonally with unequal local deltas
- **THEN** the pointer draft shows equal width and height with the same center, and releasing Shift before committing restores unconstrained extents
