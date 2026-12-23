## ADDED Requirements

### Requirement: Edit and save one SCAD file

Scadence SHALL open one existing `.scad` file, show it in the editor, and save edits to the opened path. It SHALL preserve unsaved edits if a save fails and SHALL NOT silently discard them when replacing the open document.

#### Scenario: Edit and save a dimension

- **WHEN** a user opens an existing model, changes a dimension, and saves
- **THEN** the opened file contains the edited value and the editor shows the document as saved

### Requirement: Render the saved file explicitly

Scadence SHALL run a configured or discovered usable OpenSCAD CLI in the background only on explicit Render. It SHALL require a saved, clean document, resolve relative paths from the original source location, and show progress or an actionable error. It SHALL NOT publish stale job results after the document is switched or a newer save supersedes the request.

#### Scenario: Render a model with a relative include

- **WHEN** the user starts Render on a saved model that includes a local SCAD file
- **THEN** OpenSCAD can resolve the included file, the UI remains responsive, and the resulting geometry is shown on success

#### Scenario: CLI cannot start

- **WHEN** the configured or discovered executable is missing or cannot run
- **THEN** Scadence reports the problem and how to select a usable executable

### Requirement: Display an interactive preview and preserve the last good result

Scadence SHALL display valid render output as a mesh that can be orbited, zoomed, and fitted to the view. It SHALL report render or mesh failures and, if a previous mesh exists for the same file, keep it visible and mark it stale after a failed render.

#### Scenario: Successful edit changes the preview

- **WHEN** a user saves a dimension edit and successfully renders it
- **THEN** the viewport shows the updated geometry instead of the previous result

#### Scenario: A syntax error follows a successful render

- **WHEN** a subsequent saved version fails to compile
- **THEN** Scadence shows the compiler error and keeps the previous mesh visible with a stale indication
