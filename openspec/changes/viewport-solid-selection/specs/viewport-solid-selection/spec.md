## ADDED Requirements

### Requirement: Visible solid edges and face highlighting

The visual-model viewport SHALL draw depth-tested feature edges on selected and unselected visible bodies without drawing the internal diagonals of a triangulated planar face. Hovering over an eligible visible planar face SHALL draw its cyan perimeter without filling it. Selecting a face SHALL fill that face in cyan and keep it highlighted when the pointer leaves; selecting a body SHALL highlight the body as a whole.

#### Scenario: Hover and then select the side of a box
- **WHEN** the pointer moves over the visible side of an unselected box
- **THEN** the perimeter of that whole side is cyan, its interior is not filled by hover, and no internal triangle diagonal is drawn
- **AND** clicking fills only that side while leaving the other faces neutral

#### Scenario: Occlusion and hidden bodies
- **WHEN** one visible body obscures another at the pointer
- **THEN** the back body cannot be hovered or picked through the front body
- **AND** an item hidden in Items neither renders nor intercepts hits

### Requirement: Select visible solid seams

The viewport SHALL allow selecting depth-tested feature edges on visible solids, including seams on finished chamfers and fillets, without making internal tessellation edges pickable. Connected segments along the same face boundary SHALL highlight and select together in cyan. Shift-click SHALL toggle an edge; selection alone SHALL NOT modify source or make unsupported edges eligible for edge treatments.

#### Scenario: Select a finished fillet seam
- **WHEN** a user clicks the visible seam between a fillet band and a flat face, then Shift-clicks the other visible seam of the band
- **THEN** both seams remain highlighted as two edges, and no new Fillet or Chamfer action is offered for them

### Requirement: Mixed face and body selection gestures

In the idle visual-model viewport, click SHALL replace the selection with the frontmost eligible face, double-click SHALL replace it with the hit body, Shift-click SHALL toggle the hit face, and Shift-double-click SHALL add the hit body without clearing other selections. A double-click SHALL be treated as one body gesture and SHALL NOT also leave a face toggle in the selection. Mixed selections SHALL support faces and whole bodies from different items without duplicating face selections on a selected whole body. Selection gestures SHALL NOT edit source, History, or geometry.

#### Scenario: Mix a face and a whole body
- **WHEN** the user Shift-clicks a face on Box A and Shift-double-clicks Box B
- **THEN** A's selected face and all of B are highlighted together, with no extra selected face on B
- **AND** Shift-double-clicking A later promotes A to whole-body selection without counting its face twice

#### Scenario: Keep Items and the viewport in sync
- **WHEN** the user clicks a body in Items or Shift-clicks to toggle that body
- **THEN** the same selection updates in the viewport
- **AND** clicking empty space without Shift clears the selection

#### Scenario: Preserve explicit modeling inputs
- **WHEN** the selection contains a mix of faces and whole bodies
- **THEN** existing body tools do not infer a target, cutter, or plane from that mix
- **AND** an active sketch, placement, or Extrude tool handles its own input without also changing solid selection
