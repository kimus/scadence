## ADDED Requirements

### Requirement: Fillet selected box edges

An edge-only selection on a single supported box-shaped body SHALL offer Fillet. The user SHALL be able to apply one positive finite radius using Apply or Return. Escape SHALL discard the draft, and the camera SHALL remain unchanged. The resulting body SHALL preserve the target item ID, name, and visibility. The source SHALL reference named adjacent-face pairs and store the radius as an editable numeric expression in one undoable Fillet History step.

#### Scenario: Round one edge instead of beveling it
- **WHEN** a user selects a straight edge of a supported box and applies Fillet
- **THEN** the flat faces meet a rounded quarter-circle profile at the chosen radius, the other unselected edges remain sharp, and Undo removes the Fillet as one edit

#### Scenario: Round a full box
- **WHEN** all edges of a box are selected and a valid radius is applied
- **THEN** the edge rounds meet in rounded three-edge corners without unwanted sharp joins or holes

#### Scenario: Reopen and edit a fillet
- **WHEN** a user resizes a box within the supported limits, edits the Radius in History, and saves and reopens the model
- **THEN** the named edges are still rounded at the edited radius and the target metadata is preserved

### Requirement: Diagnose unsupported fillets

Fillet SHALL reject a radius that is not positive and finite or is at least half any relevant dimension perpendicular to a selected edge. It SHALL reject duplicate edges, references outside the target, and a selection with exactly two incident edges at a box corner. An invalid viewport draft SHALL leave the source unchanged. An invalid rebuild SHALL report a Fillet issue and SHALL NOT silently alter the affected edges or radius.

#### Scenario: Do not silently fillet a third edge
- **WHEN** exactly two edges at a corner are selected for Fillet
- **THEN** the tool explains which selection needs adjustment and does not create a Fillet step

#### Scenario: A resize makes the radius invalid
- **WHEN** an upstream edit shrinks a box beyond a Fillet's radius limit
- **THEN** History identifies the failed Fillet, downstream dependents are blocked, and independent current geometry remains available
