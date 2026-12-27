## ADDED Requirements

### Requirement: Open a native document from the command line

Scadence SHALL accept a positional `.scadence` file path and open that document in the normal desktop UI with the same editing and preview behavior as **File → Open File…**. Bare launch and existing Rune tooling invocations SHALL remain available.

#### Scenario: Open the finished pegboard by relative path

- **WHEN** a user runs `scadence examples/pegboard-finished.scadence` from the repository root
- **THEN** the desktop UI opens that file as the active editable document with its normal model preview, rather than starting a blank document or exporting a movie

#### Scenario: The requested document cannot be opened

- **WHEN** a user passes a positional `.scadence` path that cannot be opened
- **THEN** Scadence reports the failure and identifies the requested path rather than silently launching as if no path were supplied

#### Scenario: Launch without a document path

- **WHEN** a user runs bare `scadence` or invokes an existing Rune tooling command without a positional document
- **THEN** the normal desktop startup or requested tooling behavior, respectively, remains unchanged
