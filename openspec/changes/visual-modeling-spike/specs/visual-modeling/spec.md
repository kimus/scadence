## ADDED Requirements

### Requirement: Visual model documents
Scadence SHALL offer a separate **New Model** action that opens a viewport-first model tab with source available on demand. A visual model SHALL save as one `.scadx` file containing the sketch, feature, body identity and name, and source parameters. Existing `.scad` and plain-text workflows SHALL remain unchanged.

#### Scenario: Reopen a visual model
- **WHEN** a user saves a visual model containing a named body and a formula, closes it, and reopens the `.scadx` file
- **THEN** the same body, editable sketch and extrusion steps, and unchanged formula SHALL be restored without needing companion files

#### Scenario: Continue using ordinary SCAD
- **WHEN** a user creates a file with **New File** or opens an ordinary `.scad` file
- **THEN** the existing code-and-preview workflow SHALL remain available without requiring visual-model declarations

### Requirement: XY rectangle and extrusion
Scadence SHALL allow the user to draw one anchored rectangle on the XY plane and extrude it into one body. Editing the rectangle dimensions SHALL keep its placement anchor fixed. Persistent model parameters and OpenSCAD expressions SHALL be available to supported dimension and height fields without rewriting expressions to their evaluated values.

#### Scenario: Rebuild after sketch and parameter edits
- **WHEN** a user draws a 20 × 30 rectangle, extrudes it with `height / 2` where `height = 20`, changes the rectangle width to 40, and changes `height` to 30
- **THEN** the same body SHALL rebuild to 40 × 30 × 15 with the same rectangle anchor and unchanged extrusion formula
- **AND** these edits SHALL update the existing steps instead of appending steps or resetting the camera

#### Scenario: Update the model in source
- **WHEN** a user changes a supported dimension or model parameter in valid `.scadx` source
- **THEN** the visual fields and preview SHALL reflect the edit without replacing the body identity

### Requirement: Items and History are distinct views
The visual workspace SHALL show grouped **Sketches** and **Bodies** in Items on the left, and a chronological History drawer opened by a button on the right preview toolbar. Items SHALL support selection, rename, and hide/show. History SHALL expose editable sketch and extrusion steps. Visibility SHALL affect presentation only.

#### Scenario: Hide or rename an item
- **WHEN** a user hides a sketch used by the extrusion and renames the resulting body in Items
- **THEN** the extrusion SHALL remain valid, History SHALL still contain the same two steps, and the body SHALL show its new display name without changing its identity
- **AND** hiding and showing the body SHALL change viewport visibility without deleting or disabling its generating step

### Requirement: OpenSCAD-backed evaluation and diagnostics
Scadence SHALL lower supported `.scadx` declarations to ordinary OpenSCAD and evaluate the result in-process. Invalid source or a failed rebuild SHALL report a diagnostic and SHALL NOT be silently rewritten or replace the last good preview with an invalid result.

#### Scenario: Verify equivalent ordinary OpenSCAD
- **WHEN** a supported rectangle-and-extrusion model is lowered and evaluated as ordinary OpenSCAD
- **THEN** it SHALL produce the equivalent solid with the same placement and dimensions and require no Scadence-specific syntax

#### Scenario: Recover from invalid source
- **WHEN** a user temporarily breaks the sketch reference or extrusion expression and later fixes it
- **THEN** the failure SHALL be reported and the last good mesh marked stale while invalid, and a successful rebuild SHALL clear the stale notice
