# openscad-geometry-import Specification

## Purpose

Convert evaluated OpenSCAD geometry into a self-contained Scadence document that can be moved or reopened without its original source or sidecar files. The imported body preserves geometry without inventing editable feature history.

## Requirements

### Requirement: Convert evaluated OpenSCAD geometry to a native document

Scadence SHALL support `.scad` to `.scadence` conversion through the export CLI and **File → Export…**. It SHALL evaluate OpenSCAD in-process and resolve relative includes and imports from the input document's directory, not the output directory. The CLI SHALL use the source's default parameters. The desktop SHALL use the current buffer and active Customize overrides without saving or changing the input document. This conversion SHALL follow the same overwrite, source protection, and complete-output rules as model export.

#### Scenario: Convert a saved OpenSCAD model with a relative dependency

- **WHEN** a user runs `scadence export project/part.scad --output output/part.scadence` and the source includes a file relative to `project/`
- **THEN** Scadence resolves the dependency from the source directory and writes the evaluated solid to the native destination without changing the source or its dependency

#### Scenario: Convert an OpenSCAD document from the desktop

- **WHEN** the user exports a native document from an open `.scad` tab with valid unsaved edits and active Customize overrides
- **THEN** the imported solid reflects that buffer and the active overrides
- **AND** the export leaves both the stored OpenSCAD file and the active document unchanged

#### Scenario: The input cannot produce an importable solid

- **WHEN** an OpenSCAD dependency is missing, evaluation fails, or the evaluated result contains no valid solid mesh
- **THEN** Scadence reports why it could not import the geometry and publishes no new or replacement native document

### Requirement: Embed a portable imported body without reconstructed history

The generated `.scadence` file SHALL embed the evaluated mesh and reopen without the original source or sidecar files. Scadence SHALL display it as an imported body in Items and the viewport, and tell the user that editable feature history was not reconstructed. It SHALL NOT invent sketches, extrusions, or fillets for the source operations, or expose tools that require analytic feature data the imported body does not have.

#### Scenario: Reopen the converted pegboard after moving the native file

- **WHEN** a user converts the exported pegboard `.scad` back to `.scadence`, moves only the generated native file elsewhere, and opens it after the OpenSCAD source and any dependencies are inaccessible
- **THEN** the native file opens and displays an imported body with equivalent dimensions and all 50 through openings
- **AND** it does not show fabricated editable construction steps

#### Scenario: Reject invalid embedded mesh data

- **WHEN** a native document contains an imported mesh with non-finite coordinates, indices beyond its vertex list, or a payload that exceeds supported mesh limits
- **THEN** Scadence reports the invalid imported body and does not render it as a valid solid
