## 1. Compatibility and embedding

- [x] 1.1 Build and launch the existing macOS shell; record the Rust toolchain, Rune pin, and any build blockers.
- [x] 1.2 Check the candidate revision, Rune compatibility, dependency scope, and license. Attempt a minimal embed if those checks permit it; record any blocker before proceeding.

## 2. Editing prototype

Use Rune Kit's native `CodeEditor` and `TextEdit` model. The OpenCode embedding and highlighting API findings are recorded in the design.

- [x] 2.1 Mount Rune Kit's `CodeEditor`, wire a tree-sitter-openscad highlighter, and verify that a keyboard edit updates the visible highlighted text.
- [x] 2.2 Verify native caret placement, drag selection, replacement, and IME composition and commit. Display a sample diagnostic on a known text range.
- [x] 2.3 Verify the editing loop and position mapping with Unicode and tabs. Add a focused automated range or highlight conversion check and record manual macOS IME steps.

## 3. Evidence and decision

- [x] 3.1 Record native editor typing and scrolling results on a named large real-world `.scad` file, including build profile, fixture size, whole-document work per edit, and any highlight limits.
- [x] 3.2 Record the editor recommendation and reproduction steps in the design. Compare against the OpenCode embed findings, distinguish observed from blocked checks, and state whether the evidence justifies a separate buffer or further adaptation.
