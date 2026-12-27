## ADDED Requirements

### Requirement: Acquire temporary sketch guide references by hovering

When Snap to Guides is enabled and a tool is placing a point in the active sketch, the viewport SHALL acquire a finite straight edge, endpoint, or midpoint after a brief continuous hover and show a small pickup marker. Moving away before the dwell completes SHALL NOT acquire the reference. The aid SHALL retain up to two distinct references per placement, replacing the oldest on a third pickup. Snap to Guides SHALL remain off by default and independent from Geometry Snap and Grid Snap.

#### Scenario: Acquire references without clicking

- **WHEN** the user briefly pauses over a midpoint and then over a different straight edge
- **THEN** each is marked on pickup, both are available during this placement, and no document content changes

#### Scenario: A quick pass does not pick up a reference

- **WHEN** the cursor passes over an endpoint without dwelling
- **THEN** no reference is acquired

### Requirement: Snap to infinite guides and guide crossings

A picked straight edge SHALL supply unbounded outward continuations outside its finite extent. A picked endpoint or midpoint SHALL supply infinite horizontal and vertical guides in sketch coordinates. Two distinct picked points SHALL also supply a full guide through both at their exact angle. Guide strokes SHALL appear in dark purple only near an eligible alignment or crossing, and SHALL be clipped to the viewport. Within snap tolerance, an eligible crossing of guides from different references, or of a guide with a finite sketch line, SHALL take priority over an arbitrary point along an edge or guide. Existing geometry snap sites SHALL take priority over crossings involving guides, and grid snapping SHALL remain the fallback. Guide snaps SHALL respect the active placement restrictions.

#### Scenario: Place a point at an alignment crossing

- **WHEN** the cursor approaches the crossing of a horizontal guide from one midpoint and a vertical guide from another endpoint
- **THEN** the viewport shows both guides and the snap point at their exact crossing
- **AND** if an eligible direct geometry snap is present, direct snap behavior wins

#### Scenario: Snap at a guide crossing an existing line

- **WHEN** the cursor approaches the crossing of an acquired guide and a finite sketch line, away from existing snap dots
- **THEN** the placement snaps to the exact crossing instead of sliding along the line or guide

#### Scenario: Align to two picked-up points at an angle

- **WHEN** the user hovers to pick up two non-axis-aligned snap points and approaches the line through them beyond either point
- **THEN** the viewport can snap to that exact alignment without drawing a connecting line

#### Scenario: Extend a diagonal for placement only

- **WHEN** the cursor approaches a picked diagonal edge's continuation far beyond its endpoint
- **THEN** the placement can snap to the continuation without extending the existing edge

### Requirement: Guide placements do not persist a relationship

A committed guide point SHALL save exact sketch coordinates without creating a guide drawing, link, or constraint. Placing a point, pressing Escape, switching tools or sketches, disabling guides, or invalidating the reference geometry SHALL clear the guides for that placement.

#### Scenario: Continue a line chain after guided placement

- **WHEN** a guide crossing is used to place a Line vertex
- **THEN** that vertex is stored as exact coordinates and the next placement starts without acquired references
