# model-format-export Specification

## Purpose

Export the visible finished solids of a native Scadence model for 3D printing or stock OpenSCAD. The desktop and CLI use the same converter and publish completed outputs without modifying the source model.

## Requirements

### Requirement: Convert geometry from the CLI and desktop

Scadence SHALL provide `scadence export <input> --output <path>` and **File → Export…**. The CLI SHALL select the conversion from the input and output extensions. The desktop SHALL offer STL, 3MF, and OpenSCAD for native documents and Scadence imported geometry for OpenSCAD documents. Both entry points SHALL carry out supported conversions without launching an external conversion program. The desktop SHALL use the active document contents, including valid unsaved changes, without saving or changing the source document.

#### Scenario: Export a saved native model from the CLI

- **WHEN** a user runs `scadence export examples/pegboard-finished.scadence --output pegboard.3mf` with a valid destination
- **THEN** Scadence writes the 3MF without opening an editable window or modifying the source file

#### Scenario: Export a native model with unsaved edits from the desktop

- **WHEN** a user chooses **File → Export…** for a native model with valid unsaved edits, chooses STL, and picks a valid destination
- **THEN** the STL reflects the active buffer, not the last saved file or a stale preview
- **AND** the file on disk and the document's unsaved edits are left unchanged

#### Scenario: Request an unsupported conversion

- **WHEN** a user requests an unsupported input and output extension pair such as `.scadence` to `.step`
- **THEN** the CLI reports the unsupported pair, lists the supported pairs, and exits nonzero without creating a file

### Requirement: Export only visible finished solids

Scadence SHALL evaluate the requested native document contents and export the current visible solids. It SHALL exclude sketches, hidden bodies, consumed intermediate bodies, and transient tool previews. It SHALL report evaluation errors, unresolved modeling steps, or an empty visible result instead of publishing an incomplete or empty export.

#### Scenario: Export the finished pegboard with hidden cutters

- **WHEN** a user exports `examples/pegboard-finished.scadence` as STL, 3MF, or OpenSCAD
- **THEN** the exported geometry contains only the finished visible plate, preserving its 200 × 200 mm footprint, 4 mm thickness, and all 50 through openings
- **AND** it does not include the slot pattern cutters, sketches, or previous versions of the plate

#### Scenario: A current model step fails

- **WHEN** the current model cannot be evaluated but the desktop still displays an earlier valid preview
- **THEN** export reports the evaluation failure and does not export the stale preview or publish a partial result

#### Scenario: No visible finished solids

- **WHEN** a native document contains only sketches or every finished solid is hidden
- **THEN** export reports that there are no visible finished solids and publishes no output

### Requirement: Write interoperable STL and 3MF for printing

Scadence SHALL write a binary STL with coordinates in millimeters, despite STL having no unit metadata. It SHALL write a valid 3MF Core package with explicit millimeter units and a separate named object and build item for each visible body. Neither print conversion SHALL implicitly union separate bodies.

#### Scenario: Export multiple visible bodies

- **WHEN** a user exports a model with two separate visible bodies as STL and 3MF
- **THEN** the STL contains triangles for both bodies at their original positions and millimeter scale
- **AND** the 3MF contains two separately named build objects in the same positions and explicitly declares millimeters

### Requirement: Export standalone geometry for stock OpenSCAD

Scadence SHALL produce a self-contained `.scad` file that renders in stock OpenSCAD without access to the source document, Scadence libraries, or external mesh files. The result SHALL preserve the visible finished geometry, not claim to preserve editable native feature history.

#### Scenario: Render the exported pegboard in stock OpenSCAD

- **WHEN** the exported pegboard `.scad` is moved away from the original project and rendered in stock OpenSCAD
- **THEN** OpenSCAD renders the finished plate with equivalent dimensions and all 50 through openings without missing file or module errors

### Requirement: Preserve source files and publish only completed outputs

Scadence SHALL NOT modify an input or publish a partial conversion. It SHALL reject outputs that alias the input, including through symbolic or hard links. The CLI SHALL refuse to overwrite existing files by default; the desktop SHALL require explicit confirmation before replacement. A failed or canceled conversion SHALL leave the requested destination unchanged. The CLI SHALL exit nonzero on conversion or publication failure.

#### Scenario: The destination already exists

- **WHEN** a user selects an existing destination
- **THEN** the CLI refuses the overwrite, and the desktop replaces it only after explicit confirmation and successful conversion

#### Scenario: The output aliases the source

- **WHEN** the destination refers to the source through a different path, symbolic link, or hard link
- **THEN** Scadence rejects the export and leaves the source bytes unchanged even if desktop replacement was confirmed

#### Scenario: A confirmed replacement fails

- **WHEN** conversion, writing, or finalization fails after the desktop user confirms replacement
- **THEN** the existing destination remains intact and no partial output is left at the requested path
