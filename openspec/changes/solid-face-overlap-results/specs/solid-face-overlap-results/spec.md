## ADDED Requirements

### Requirement: Offer results for positive-volume overlaps of the resized solid

A supported solid-face draft SHALL first resize the selected solid in place for either push or pull. The result group SHALL appear only when that resized candidate overlaps exactly one other visible current body by positive volume, not merely when bounding boxes overlap or surfaces touch. It SHALL show New Body, Union, Intersect, and Subtract in that order, with an accessible label for each segment. Union SHALL be the default for a newly detected overlap. Changing the sign of the face movement SHALL NOT switch the result mode for the same neighbor.

#### Scenario: Push inward without overlap
- **WHEN** a user pushes a face inward and the resized solid does not overlap another visible body
- **THEN** the solid shrinks in place and the result group remains hidden

#### Scenario: Distinguish touching from penetration
- **WHEN** a pull brings the resized solid into contact with a neighbor and then pushes material past that contact
- **THEN** the group stays hidden while the solids only touch and appears with Union selected when their shared volume is positive

#### Scenario: More than one neighbor overlaps
- **WHEN** the resized candidate overlaps multiple visible bodies
- **THEN** the editor explains that the Boolean choice is limited to one neighbor and permits only a separate resize, without choosing any neighbor automatically

### Requirement: Preview and apply the chosen result with explicit operands

The draft SHALL preview the selected result without editing source or History. New Body SHALL keep the resized solid and neighbor separate. Union SHALL combine both solids; Intersect SHALL keep only their shared volume. Union and Intersect SHALL consume the neighbor and retain the resized body's item ID. Subtract SHALL remove the neighbor's overlap from the resized solid and leave the neighbor unchanged. All results SHALL preserve the resized body's item identity and display metadata.

The editor SHALL confirm only the current valid preview with Enter or Tab. Outside clicks and camera navigation SHALL leave the draft open. Escape SHALL discard the draft. A committed result SHALL use source-backed operand bindings and one undoable edit; a later rebuild SHALL NOT substitute a different neighbor. Existing saved solid-face and sketch-region extrusions SHALL keep their semantics.

#### Scenario: Subtract from the resized body
- **WHEN** a user chooses Subtract for one overlapping neighbor and confirms
- **THEN** the resized body loses the shared volume, the neighbor keeps its original geometry and metadata, and one Undo restores the original arrangement

#### Scenario: Do not commit an older overlap result
- **WHEN** a user moves the face again or changes the result while the previous preview is still being calculated
- **THEN** a late answer cannot replace the newest draft or be committed as if it matched the current input
