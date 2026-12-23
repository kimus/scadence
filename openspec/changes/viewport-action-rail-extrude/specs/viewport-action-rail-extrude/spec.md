## ADDED Requirements

### Requirement: Camera-preserving sketch face picking

Entering sketch face selection or reselection SHALL preserve the current camera orientation, zoom, and framing. The viewport SHALL highlight and select visible enclosed sketch faces from that view. It SHALL NOT manufacture a selection when the sketch is edge-on and cannot be hit reliably.

#### Scenario: Select a face in an oblique view
- **WHEN** a user orbits to an oblique view, activates Select Faces, and clicks an enclosed sketch area
- **THEN** the same camera is used for picking and highlighting, and the selected face is the one under the pointer

#### Scenario: Picking is ambiguous edge-on
- **WHEN** the projection of the sketch plane is effectively edge-on
- **THEN** the editor does not pick a face or rotate the camera automatically and indicates that the user can orbit to continue

### Requirement: Selection-aware modeling action rail

The viewport SHALL offer a compact native action rail that shows the applicable existing modeling actions for the current selection. Each action SHALL have a readable label and accessible name. Items and Code entry points SHALL remain available. Actions that are not implemented SHALL NOT appear as active commands.

#### Scenario: Change selection context
- **WHEN** the selection changes from a sketch to one or more sketch faces and then to a body
- **THEN** the rail offers sketch actions, then Extrude and Deselect, then applicable body actions such as Split and, when there is another eligible solid, Subtract and Intersect

### Requirement: Explicit Box and Line placement

Choosing Add Box or Draw Line SHALL start a placement tool without editing source or History. Placement SHALL use the current camera and show a hover preview on the applicable plane. Add Box SHALL use the active sketch plane or world XY when no sketch is active. Draw Line SHALL use the active sketch plane and offer snapping to nearby sketch geometry. Cancellation SHALL leave the model unchanged. An effectively edge-on plane SHALL NOT accept a placement click.

#### Scenario: Place a Box at a chosen point
- **WHEN** the user starts Add Box and clicks a visible point on the placement plane
- **THEN** the Box's base corner is at that point, the camera is unchanged, and the editor makes one undoable Box source edit

#### Scenario: Draw a Line with two picks
- **WHEN** the user starts Draw Line and clicks a first point on the sketch plane
- **THEN** the editor anchors the preview without creating a line in Code or History
- **AND** clicking a distinct second point commits one Line drawing in the existing Sketch step, preserving geometry-linked snaps where applicable

#### Scenario: Cancel placement
- **WHEN** the user presses Escape while placing a Box or after picking the first Line point
- **THEN** the placement preview disappears and neither source nor History changes

### Requirement: Interactive Extrude distance

Starting Extrude on selected sketch faces SHALL create a draft without editing the source or adding a History step. The viewport SHALL keep the selected footprint highlighted, show an arrow aligned to the extrusion direction and an editable distance near the selection, and preview valid distances as the user drags or types. The numeric field SHALL remain usable in views where the arrow's direction cannot be dragged reliably. Enter, Tab, and a primary click outside the extrusion controls SHALL commit a valid draft. Interacting with the arrow or a solid result control SHALL NOT itself commit. Escape SHALL cancel the draft without an explicit Cancel button.

#### Scenario: Drag or type a distance and commit
- **WHEN** the user drags the extrusion arrow in an oblique view, then types a valid distance and presses Enter
- **THEN** the preview reflects the draft and the editor commits one undoable Extrude statement with the accepted distance, while preserving the original face references

#### Scenario: Cancel or reject a draft
- **WHEN** the user presses Escape while drafting, or attempts to confirm an invalid distance
- **THEN** Escape discards the draft and restores the committed preview, while an invalid distance keeps the tool open with a diagnostic and does not change source or History
