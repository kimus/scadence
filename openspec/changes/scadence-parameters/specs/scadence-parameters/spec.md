## ADDED Requirements

### Requirement: Explicit model parameters

Scadence Script SHALL support `const name = parameter(defaultValue, options);` for explicitly exposed numeric inputs. The default SHALL be a finite numeric literal and SHALL be usable in subsequent numeric expressions. Options SHALL support an optional label, description, minimum, maximum, and positive step. A step defines an increment from the minimum if present, or from zero otherwise. Invalid defaults and invalid option declarations SHALL produce diagnostics rather than being silently normalized. Ordinary numeric constants SHALL NOT appear in Parameters.

#### Scenario: Expose editable inputs without exposing derived values
- **WHEN** a model declares `holes_x` with `parameter(5, { label: "Slots per row", min: 1, max: 20, step: 1 })` and defines the width separately as `holes_x * pitch_x`
- **THEN** the panel exposes Slots per row with a value of 5, and the derived width remains a source expression rather than appearing as a control

### Requirement: Source-backed Parameters drawer

For visual models with exposed inputs, the native editor SHALL offer a Parameters drawer that can be used without opening Code. A valid commit SHALL update only the default literal in one undoable source edit, use the normal preview rebuild, and be saved with the document. An invalid edit SHALL leave the source and preview unchanged and show a field error. Parameters SHALL NOT create geometry steps in History. Ordinary `.scad` Customize behavior SHALL remain unchanged. Each row SHALL show the label and editable value side by side, with any optional description spanning both columns underneath. An input with a declared step SHALL also provide decrement and increment buttons, each making one undoable change when the next value is allowed. At a limit, the corresponding button SHALL be disabled.

#### Scenario: Resize the pegboard without opening Code
- **WHEN** Slots per row is changed from 5 to 6 through Parameters with Row pairs at 5
- **THEN** the document becomes dirty, the source stores the new default, and the rebuilt board is 240 mm wide with 60 open through-slots

#### Scenario: Reject invalid slot counts
- **WHEN** a user tries to commit a fractional value or a value outside the declared range
- **THEN** the panel explains the invalid value and does not change the document or rendered model

#### Scenario: Step a bounded value from the drawer
- **WHEN** a user clicks the plus button on a value with a declared step
- **THEN** the next valid value is committed without opening Code, or the button is disabled if the next step exceeds the maximum

#### Scenario: Undo, redo, and reopen a committed parameter value
- **WHEN** a user commits a valid value, undoes it, redoes it, and saves and reopens the model
- **THEN** Undo and Redo update the field and the rebuilt preview in step with the source, and reopening restores the saved value and its resulting model
