## ADDED Requirements

### Requirement: Select enclosed sketch faces for Extrude

The viewport SHALL allow users to select one or more enclosed faces in a sketch formed by straight lines and existing rectangle and slot boundaries. One Sketch step SHALL contain all its drawings. Extruding a face SHALL NOT consume the sketch or prevent reuse of that face. Existing one-profile Extrude statements SHALL remain valid.

#### Scenario: An intersecting divider creates two selectable faces
- **WHEN** a straight divider crosses a slot from one boundary to the other
- **THEN** the viewport offers two independently selectable half-slot faces
- **AND** selecting both halves extrudes a full slot without an internal seam

#### Scenario: An open line does not create a face
- **WHEN** the divider stops inside the slot before reaching the opposite boundary
- **THEN** the slot remains one selectable face and the open line is still drawn

#### Scenario: Select a face with holes or fill a hole
- **WHEN** a rectangle encloses two nonoverlapping slots and the user selects the material around them
- **THEN** the selection includes both inner boundaries and Extrude leaves both slots open
- **AND** adding one slot interior to the selection fills only that slot

### Requirement: Source-backed boundaries follow geometry

Viewport selections SHALL be written to Scadence Script as references to the selected outer and inner boundaries, not screen coordinates, mesh indices, or unlinked numeric point snapshots. Boundaries SHALL resolve the same way after reopening the file. Shared edges between selected faces SHALL NOT become part of the stored extrusion boundary.

#### Scenario: Resize a divided slot
- **WHEN** the user changes slot width while the divider still reaches both sides and the selected boundaries still exist
- **THEN** existing half-slot and full-slot Extrudes both rebuild at the new width without asking for reselection

#### Scenario: Subdivide an existing extrusion footprint
- **WHEN** the user adds a divider inside an already-extruded whole slot without changing its outer boundary
- **THEN** the existing Extrude stays whole while the viewport offers the two halves for new selections

### Requirement: Missing boundaries are recoverable History errors

If an extrusion boundary is missing or ambiguous, the editor SHALL report the error on its Extrude step, keep the current valid sketch drawn and editable, and mark dependent features blocked. Any displayed last-good geometry for failed or blocked steps SHALL be identified as stale and SHALL NOT be used as current geometry. Reselecting a face SHALL update the original Extrude step as an undoable source edit.

#### Scenario: Remove the divider and recover only the affected extrusion
- **WHEN** a shared sketch has a full-slot Extrude and a half-slot Extrude and the divider is removed
- **THEN** the full-slot Extrude remains valid, the sketch draws without the divider, and only the half-slot Extrude reports a missing boundary
- **AND** choosing a replacement face updates that step without adding another Extrude or silently substituting the whole slot
