## ADDED Requirements

### Requirement: Move Face resizes the underlying shape
A drag on a supported solid face or rounded handle SHALL start Move Face, which changes the dimensions of the underlying body or opening. The system SHALL keep Extrude Face available as a separate command for extending or trimming the finished surface. Sketch-region Extrude SHALL retain its existing behavior.

#### Scenario: Resize a finished body instead of making a ledge
- **WHEN** the user drags a supported outer side, top, or bottom of a finished slotted block
- **THEN** the underlying side or cap moves and the chamfers or fillets on its affected boundaries are rebuilt at their recorded amounts
- **AND** a cap move carries the slot-lip finish with the cap, while an outer-side move leaves the unrelated slot's position and dimensions unchanged
- **AND** no ledge is left at the old face position

#### Scenario: Extend a finished face intentionally
- **WHEN** the user explicitly chooses Extrude Face on the same supported finished face
- **THEN** the existing finished-face Extrude behavior remains available, without replaying upstream finishes at the new face position

### Requirement: Rounded patches act as dimension handles
The system SHALL treat supported rounded slot ends, rounded rectangles, and corner or edge finishes on supported shapes as handles for a whole-shape resize. One selected side SHALL keep the opposite side fixed. Selecting opposite sides on one axis SHALL move them by the same amount in opposite directions and keep their center fixed.

#### Scenario: Lengthen a slot from an inner or outer rounded end
- **WHEN** the user drags one rounded end along the slot axis, on either a through-slot opening or a slot-shaped solid
- **THEN** the full outline length changes, the opposite end stays fixed, and the width and end radius are unchanged
- **AND** a through-opening resize does not move the surrounding body's outer faces

#### Scenario: Change a slot's width from a straight wall
- **WHEN** the user moves one straight slot wall across the slot
- **THEN** the other straight wall stays fixed and both ends are rebuilt as tangent semicircles with radius equal to half the new width

#### Scenario: Resize an outer rounded rectangle
- **WHEN** the user drags a rounded corner or edge of a supported rectangular outline
- **THEN** the outline's extent changes on the chosen axis, the other axis is unchanged, and the corner radii and finish amounts are preserved
- **AND** if the gesture is ambiguous, the system presents the available axes rather than guessing

#### Scenario: Move two selected sides
- **WHEN** the user resizes two opposing sides at once by a given distance
- **THEN** each side moves by that distance and the center is unchanged
- **AND** compatible faces on perpendicular axes can be resized in the same draft without changing unselected extents

### Requirement: The move preserves source and history
The system SHALL commit a validated move as one editable History step and one undoable edit, using logical references and retaining the body's item identity. It SHALL preserve the local drawing geometry and expressions of the driving sketch and SHALL NOT stretch attached sketches or silently retarget references.

#### Scenario: Rebuild after a dimension edit or reopen
- **WHEN** the user saves and reopens a moved slotted block, or changes a compatible upstream parameter
- **THEN** the move and finishes are evaluated from the same logical extents and boundaries, not render triangles
- **AND** a single Undo after the move in its editing session restores the previous model

#### Scenario: An attached sketch follows its face
- **WHEN** a sketch is attached to the moved logical face and its reference can follow without creating a circular dependency or changing its intended face
- **THEN** it translates with that face while all of its local drawing sizes and expressions stay unchanged
- **AND** attachments to unaffected or explicitly historical faces are not redirected

### Requirement: Invalid resize drafts do not alter the model
The system SHALL show a live Move Face draft and apply only its current validated geometry. A move that collapses a shape, closes a through-slot, loses a reference, or leaves too little room for a recorded finish SHALL report the cause and SHALL NOT commit, drop a finish, or choose another target.

#### Scenario: Existing finish does not fit after a push
- **WHEN** the user pushes a face far enough that a recorded fillet or chamfer would no longer fit
- **THEN** the draft reports the invalid finish, keeps the document unchanged, and allows correction or Escape

#### Scenario: Confirm or cancel using shared viewport shortcuts
- **WHEN** the user adjusts a draft, clicks another compatible handle, or moves the camera
- **THEN** the source remains unchanged until Enter or the final forward Tab confirms the valid current draft
- **AND** Escape cancels the draft without creating a History step
