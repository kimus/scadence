## ADDED Requirements

### Requirement: Saved sketch constraints
Scadence SHALL persist the initial relation set (fixed point, coincident, horizontal, vertical, parallel, perpendicular, concentric, equal length or radius, and line-to-arc tangent) and driving length, signed horizontal and vertical point offsets, and radius dimensions in the editable model. References SHALL identify supported sketch geometry stably, independently of display tessellation. Existing models without constraints SHALL retain their behavior.

#### Scenario: Resize a bracket from Parameters
- **WHEN** a user changes the width of a constrained bracket with two equal-radius holes located by offsets from opposite edges
- **THEN** the solved profile changes width, each hole retains its edge offset and radius relation, and the dependent extrusion rebuilds without reselecting the region.

#### Scenario: Preserve constrained geometry across reopen
- **WHEN** a user saves and reopens a constrained sketch with a parameter-driven radius and a line tangent to a circular arc
- **THEN** the expression, references, and tangent side are preserved and the geometry solves to the same shape within tolerance.

#### Scenario: Open a legacy model
- **WHEN** a user opens an existing model that uses sketch links but declares no constraints
- **THEN** it previews without conversion, and using geometry or grid snapping alone does not write solver constraints.

### Requirement: Contextual constraint editing
Scadence SHALL let users add, select, edit, and remove supported constraints in Sketch and distinguish under-constrained, fully constrained, redundant, and conflicting results. Under-constrained geometry SHALL remain available for modeling when it yields a valid closed region.

#### Scenario: Inspect and change a driving dimension
- **WHEN** a user inspects a dimension and edits its value or expression to a solvable value
- **THEN** Scadence highlights the affected geometry, updates the sketch, and records the edit as one undoable operation.

#### Scenario: Inspect a redundant constraint
- **WHEN** a saved constraint is redundant but compatible with the others
- **THEN** Scadence reports redundancy without dropping the constraint or blocking the solved shape.

### Requirement: Safe failure and recovery
Scadence SHALL explain invalid references, conflicts, and unsolved geometry without silently dropping constraints or substituting other reference targets. Dependent features SHALL NOT rebuild from stale or invalid geometry as though it were current.

#### Scenario: Reject a conflicting viewport edit
- **WHEN** a proposed dimension conflicts with an existing fixed dimension
- **THEN** the tool identifies the conflict, does not commit the edit, and the last valid model remains unchanged.

#### Scenario: Keep a conflicting source edit repairable
- **WHEN** a Code or parameter edit makes a saved constraint set unsolvable
- **THEN** Scadence keeps the source available for repair, marks the last good affected preview stale, and blocks affected dependent features until the conflict is resolved.
