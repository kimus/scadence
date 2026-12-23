## ADDED Requirements

### Requirement: Evaluate the candidate in the Rune shell

The spike SHALL check Rust and Rune compatibility, dependency scope, and license constraints for the OpenCode viewer, and SHALL record the result of a minimal embedding attempt if those checks permit it.

#### Scenario: Candidate cannot be embedded as-is

- **WHEN** compatibility, dependency, license, or API constraints prevent a viable embedding
- **THEN** the spike records the specific blocker and the smallest plausible adaptation or fallback, without assuming the candidate can be reused

### Requirement: Exercise editable SCAD rendering

The Rune Kit `CodeEditor` prototype SHALL render tree-sitter-highlighted SCAD and exercise keyboard, mouse, and IME input plus caret, selection, and diagnostic positioning. The spike SHALL assess the native text model before proposing a separate buffer.

#### Scenario: Keyboard, mouse, and IME update the document

- **WHEN** a tester clicks to place the caret, drags to select text, types a replacement, and composes and commits IME text
- **THEN** the highlight and visible text follow the edit, the caret and selection follow layout, and the IME commit appears once

#### Scenario: Position overlays on Unicode and tabs

- **WHEN** the tester edits a SCAD fixture containing Unicode and tabs with a sample diagnostic on a known range
- **THEN** hit-testing, the caret, the selection, and the diagnostic correspond to the intended text

### Requirement: Record the editor surface decision

The spike SHALL record what was tested, any blockers, and a reasoned recommendation comparing Rune Kit's native editor with direct reuse or adaptation of the OpenCode viewer. Where runnable, the native editor prototype SHALL provide typing and scrolling evidence from a named large real-world SCAD file and report whether individual edits trigger whole-document copying or re-highlighting.

#### Scenario: Review the spike result

- **WHEN** the spike concludes
- **THEN** a reviewer can reproduce the exercised cases, see which checks were blocked or not run, and understand why the recommended editor surface is preferable to the alternatives
