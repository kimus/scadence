## ADDED Requirements

### Requirement: Plane-owned sketch profiles

A model SHALL support multiple named sketches with local 2D coordinates and a plane for each sketch. It SHALL support a default XY plane and an XY plane offset along world Z, rounded rectangles with an optional `cornerRadius`, and straight slots with center `at`, `width`, overall `length`, and local `angle`. Sketches SHALL be able to hold multiple drawings; extrusion in this milestone SHALL require exactly one closed drawing in its input sketch. Lengths SHALL default to millimeters and angles SHALL be expressed in degrees.

#### Scenario: Extrude a slot from an offset sketch
- **WHEN** a slot with width 5, length 15, and angle 90 is drawn at `[10, 10]` on an XY plane at Z = -1 and extruded by 7
- **THEN** the resulting solid spans Z = -1 through Z = 6 and the slot's long direction is local Y

#### Scenario: Reject invalid or ambiguous extrusion
- **WHEN** a drawing has an invalid dimension or an extrusion references a sketch with multiple drawings
- **THEN** the model reports a diagnostic rather than silently changing the drawing or choosing a profile

#### Scenario: Existing visual models still work
- **WHEN** a saved visual model uses the existing standalone `rectangle(...)` declaration
- **THEN** it previews and remains editable through the existing visual workflow

### Requirement: Solid Linear Pattern cutter sets

A Linear Pattern SHALL repeat one solid body in up to three world-axis directions. Each specified axis SHALL accept an integer `count` including the seed and either `spacing` between neighbors or total `distance` from first to last. An omitted axis SHALL leave that axis unchanged. The default origin SHALL be the seed's bounding-box center. The pattern SHALL replace the seed with a single logical body, with no second copy of the seed left in Items, and SHALL occupy one History step.

#### Scenario: Pattern spacing and total distance agree
- **WHEN** a solid is patterned along X with `count: 5` and either `spacing: 40` or `distance: 160`
- **THEN** the five instances have the same placement in both cases

#### Scenario: Subtract a disconnected cutter set
- **WHEN** Subtract uses a Linear Pattern containing disconnected solids as its cutter
- **THEN** all instances cut the target in one step, the result keeps the target's stable item ID, and the cutter set stays unchanged

### Requirement: Parametric SKÅDIS-style example

The project SHALL ship a new `.scadence` example with a rounded rectangular panel and two alternating slot-row families authored as regular Linear Patterns. It SHALL use Sketch, Extrude, Pattern, and Subtract steps visible in History without changing the original `.scad` model.

#### Scenario: Widen the panel without clogging slots
- **WHEN** `holes_x` changes from `5` to `6` with the other example parameters unchanged
- **THEN** the panel grows from 200 to 240 mm wide, retains 10 physical rows, and its open through-slots increase from 50 to 60

#### Scenario: Save and reopen the edited panel
- **WHEN** the edited example is saved and reopened
- **THEN** the rebuilt board retains its item ID and display name, the cutter sets remain hidden, and the modeled steps remain visible in History
