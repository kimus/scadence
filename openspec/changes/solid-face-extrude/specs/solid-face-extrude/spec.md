## ADDED Requirements

### Requirement: Extrude a supported solid face from the viewport

The action rail SHALL offer Extrude when exactly one solid face is selected. Clicking it on an unsupported face SHALL show a top-center hint without starting a draft or changing source. Supported inputs include full named faces of a rectangular solid, whether created by Box or by extruding a rectangular sketch region, and the connected top and bottom caps of other sketch extrusions. The operation SHALL use the selected face's outward normal and a signed nonzero distance. A positive distance pulls outward; a negative distance pushes the face inward and changes the selected body without a separate result body. It SHALL preserve the current camera and provide the normal arrow, editable distance, result mode, and transient preview. Selecting a face or adjusting the draft SHALL NOT edit Code or History. Unsupported or mixed selections SHALL NOT imply an extrusion target.

#### Scenario: Extrude from a side face
- **WHEN** a user selects the right face of a box and starts Extrude
- **THEN** the draft extends in the positive world X direction, shows the distance and result mode, and confirms with one undoable source edit

#### Scenario: Cancel a solid-face draft
- **WHEN** a user changes distance or result mode and presses Escape
- **THEN** the draft disappears, the committed body returns unchanged, and no History step is added

### Requirement: Solid-face and sketch Extrude have distinct defaults

An outward solid-face Extrude SHALL default to Add to Body. The committed result SHALL use the selected body's stable item ID, name, and visibility, without leaving the prior body as a separate item. An explicit New Body mode SHALL leave the input unchanged and create an independently editable body with a new ID. Sketch Extrude SHALL continue to default to New Body. Generated source SHALL omit context-specific default result settings.

#### Scenario: Extend a named box face
- **WHEN** a 20 × 10 × 5 box is extruded 4 mm from the top in the default solid-face mode
- **THEN** there is one 20 × 10 × 9 body with the original stable ID and display metadata

#### Scenario: Keep the extension separate
- **WHEN** the same extrusion is committed as New Body
- **THEN** the original 20 × 10 × 5 box remains and a separate 20 × 10 × 4 body starts at its top face

### Requirement: Saved named face references follow source edits

The source SHALL identify a solid-face input using a supported named face on a current body, not a cursor location, render triangle, or transient patch index. It SHALL support the six named world-aligned faces of an axis-aligned rectangular solid regardless of how it was created by Box or sketch Extrude, and the top and bottom caps of a connected sketch extrusion using that extrusion's source profile, including holes. A valid resize or move SHALL rebuild the extrusion from the updated face location and dimensions. Unsupported selections, zero distances, and pushes that would eliminate the body's thickness SHALL be rejected. New Body and sketch-region Extrude still require positive distances.

#### Scenario: Resize and reopen a face extrusion
- **WHEN** a saved top-face extrusion is reopened after changing the box height from 5 to 8 and its width from 20 to 24
- **THEN** its 4 mm extension starts at the updated top with the updated width, and the Add to Body result remains keyed by the original target ID

#### Scenario: Push a selected face inward
- **WHEN** a user pushes the right face of a 20 × 10 × 5 box inward by 4 mm
- **THEN** the selected body becomes 16 × 10 × 5 without moving the opposite face, changing its item ID, or creating a separate body

#### Scenario: Extend a rectangular sketch extrusion from the side
- **WHEN** a user extrudes a 10 × 10 mm rectangle 10 mm, then selects any full side face and extrudes it again
- **THEN** the extension behaves as it does on a 10 × 10 × 10 box without replacing the original sketch or its Extrude step

#### Scenario: Extend a cap with a hole
- **WHEN** a user extrudes the top or bottom of a sketch extrusion with a connected footprint and an interior hole
- **THEN** the extension follows the cap's outward normal and preserves the hole and the source-linked footprint as they resize

### Requirement: Move a straight sketch-extrusion wall

A straight side wall of a convex, single-loop sketch extrusion SHALL offer signed Extrude on XY, XZ, or YZ, including diagonal walls. The saved wall reference SHALL use the originating sketch boundary span rather than the clicked point or mesh patches. Adjacent edges SHALL meet the moved wall, the original extrusion depth SHALL stay unchanged, and the edited solid SHALL keep its item ID. A move that collapses or reverses its edges SHALL be rejected. Curved walls and faces without a stable wall reference remain outside this requirement.

#### Scenario: Move a diagonal wall twice
- **WHEN** a user pulls a diagonal wall of an XZ triangular extrusion and then pushes the same wall inward
- **THEN** both operations reference the same source span, the opposite end planes stay fixed, and valid changes to the earlier triangle rebuild the wall moves

#### Scenario: Explain an unsupported face
- **WHEN** a user selects one unsupported solid face and clicks Extrude
- **THEN** a top-center hint explains what can be extruded and no draft is opened
