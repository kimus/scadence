## ADDED Requirements

### Requirement: Select visible straight box edges

The viewport SHALL provide distinct cyan hover and selection for straight named edges of a supported box-shaped body. A click near a frontmost visible supported edge SHALL select that edge; Shift-click SHALL toggle it. Edge selection SHALL NOT select the whole body or mutate source. The Chamfer action SHALL be available only for one or more edges from a single supported body with no other selected geometry.

#### Scenario: Select multiple edges without changing the model

- **WHEN** a user clicks a visible box edge and Shift-clicks another visible edge on the same body
- **THEN** both edges are highlighted and Chamfer is offered, without any source edit

#### Scenario: Preserve face and body gestures

- **WHEN** a user clicks within a face away from an edge, or double-clicks the body
- **THEN** face or whole-body selection still works, and Chamfer is not offered for those selections alone

#### Scenario: Ignore hidden and occluded edges

- **WHEN** a supported edge is hidden or behind another solid at the pick point
- **THEN** that edge does not highlight or intercept the viewport pick

### Requirement: Apply one source-backed equal-distance Chamfer

Chamfer SHALL apply the same positive equal setback to all selected edges in one undoable source edit and one editable History step. The result SHALL keep the target body's ID, name, and visibility. Source SHALL store each edge as the pair of named adjacent faces on the input body, not an evaluated mesh index or a fixed coordinate. Each edge SHALL appear at most once in a Chamfer. The tool SHALL preserve the camera and cancel without changes on Escape.

#### Scenario: Chamfer several box edges together

- **WHEN** a user applies a valid distance to two selected edges on a box
- **THEN** the preview shows both bevels, one Chamfer step appears in History, and Undo removes the entire operation

#### Scenario: Resize and reopen a chamfered box

- **WHEN** the box is resized without invalidating the Chamfer distance and the model is saved and reopened
- **THEN** the same named edges are chamfered at the edited distance and the original item metadata is preserved

#### Scenario: Reject an invalid setback

- **WHEN** a setback is non-finite, non-positive, or twice the setback is not strictly smaller than both dimensions transverse to every selected edge
- **THEN** Apply rejects the value without changing the model, and invalid distances introduced through source or upstream edits produce a Chamfer diagnostic rather than a cut on different edges
