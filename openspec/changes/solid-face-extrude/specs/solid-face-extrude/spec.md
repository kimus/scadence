## ADDED Requirements

### Requirement: Extrude a supported solid face from the viewport

The action rail SHALL offer Extrude when exactly one supported named planar box face is selected. The operation SHALL use the selected face's outward normal and a positive distance. It SHALL preserve the current camera and provide the normal arrow, editable distance, result mode, and transient preview. Selecting a face or adjusting the draft SHALL NOT edit Code or History. Unsupported or mixed selections SHALL NOT imply an extrusion target.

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

### Requirement: Saved named face references follow box edits

The source SHALL identify a solid-face input using a supported named face on a current box-shaped body, not a cursor location, render triangle, or transient patch index. It SHALL support the six named world-aligned box faces. A valid resize or move SHALL rebuild the extrusion from the updated face location and dimensions. Unsupported source selections and nonpositive distances SHALL be rejected rather than silently remapped or interpreted as cuts.

#### Scenario: Resize and reopen a face extrusion
- **WHEN** a saved top-face extrusion is reopened after changing the box height from 5 to 8 and its width from 20 to 24
- **THEN** its 4 mm extension starts at the updated top with the updated width, and the Add to Body result remains keyed by the original target ID
