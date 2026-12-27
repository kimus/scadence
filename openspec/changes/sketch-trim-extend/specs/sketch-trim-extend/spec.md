## ADDED Requirements

### Requirement: Preview and apply edits to standalone sketch lines

The active Sketch workspace SHALL offer Trim and Extend for standalone straight profile lines. Hover SHALL preview an eligible edit without changing the model. Clicking SHALL apply that exact edit in one undoable source change, retain the camera and keep the tool armed. Escape SHALL discard the preview without a source change.

#### Scenario: Undo a viewport line edit

- **WHEN** a user previews and clicks a valid edit, then undoes it
- **THEN** the original sketch source and geometry return in one undo

### Requirement: Trim at finite sketch crossings

Trim SHALL remove the portion containing the pick, bounded by the nearest crossings or existing line endpoints. With two bounding interior crossings it SHALL leave both outer portions. It SHALL not remove a whole line when there are no interior crossings.

#### Scenario: Remove an overshoot at a rectangle boundary

- **WHEN** a standalone line crosses a rectangle edge and the user trims the overshoot
- **THEN** the line ends at the exact crossing and the rectangle stays intact

#### Scenario: Cut out the middle of a line

- **WHEN** the user trims between two interior crossings
- **THEN** the two outside portions remain, and the survivor containing the original start retains the original line key

### Requirement: Extend to the first forward boundary

Extend SHALL choose the nearer endpoint of the picked line and move it along the line's outward direction to the first unambiguous forward crossing with an actual boundary in the active sketch. Finite rectangle and slot boundaries MAY stop the extension; guides, construction lines, imaginary continuations of other edges, and geometry in other sketches SHALL NOT.

#### Scenario: Close an undershot corner

- **WHEN** an endpoint's extension crosses two real boundaries in the forward direction
- **THEN** Extend previews and commits to the nearer crossing without moving the other endpoint or either boundary

### Requirement: Preserve source identity and refuse unsafe retargeting

An edit SHALL retain unaffected source and metadata, store changed ends at exact coordinates, and SHALL NOT silently retarget dependent links or History boundaries. If safe preservation cannot be established, the tool SHALL explain the refusal and leave the source unchanged.

#### Scenario: A split would redirect an existing link

- **WHEN** a proposed Trim would change which point an existing interior edge-fraction link selects
- **THEN** the edit is refused with a dependency explanation

#### Scenario: Extrude a cleaned-up profile

- **WHEN** the user closes an undershot corner with Extend and cuts an overshoot with Trim on an otherwise closed profile
- **THEN** the resulting region can be selected and extruded without opening Code
