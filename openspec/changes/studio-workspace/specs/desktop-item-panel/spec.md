## ADDED Requirements

### Requirement: Shared Items and Project panel
The desktop SHALL show Items and Project as tabs at the top of one collapsible Items-style panel. Items SHALL be selected by default. The panel SHALL mount only the selected tab's content, and opening a file or project SHALL NOT automatically select Project or create a separate sidebar. Users SHALL be able to access Project without an active native model, and file errors SHALL remain visible independently of the selected tab.

#### Scenario: Browse project files without opening a second panel
- **WHEN** a project opens and the user has not selected Project
- **THEN** Items is selected and the project tree does not occupy viewport space
- **WHEN** the user selects Project
- **THEN** the tree takes the place of Items inside the same panel
- **WHEN** the user selects Items again
- **THEN** the tree is hidden and Items returns

#### Scenario: Browse an open project without a model
- **WHEN** a project is open with no active model, or a text document is active
- **THEN** the shared panel can still show the project tree and open a file from it
- **AND** opening a file updates the active document without automatically changing the selected tab
