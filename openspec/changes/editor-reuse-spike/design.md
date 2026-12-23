## Context

The existing Rune shell builds and launches on macOS. OpenCode's read-only viewer embedded in a disposable probe, but its highlighting API is a blocker for direct reuse. The next prototype tests Rune Kit's native editing surface; this is still a decision spike, not a production editor.

## Goals / Non-Goals

- Test whether Rune Kit's native editor meets the required editing behavior and compare it with the recorded OpenCode findings.
- Exercise SCAD highlighting, viewport updates, input, and overlay positioning.
- Exclude OpenSCAD execution, 3D rendering, project files and saving, LSP, and cross-platform validation.

## Decisions

1. **Build on the verified shell.** Keep Rune Kit on the same Rune revision as the shell. Preserve the OpenCode embed and API findings as comparison evidence rather than adding the viewer dependency to Scadence.
2. **Start with the native buffer.** Use Rune Kit's `CodeEditor` with Rune's `TextEdit` model and a custom tree-sitter-openscad highlighter. Reuse its editing and IME behavior rather than layering on a second editable buffer. Keep parser byte ranges separate from caret positions.
3. **Exercise layout and editing.** Verify caret, selection, IME, and a sample diagnostic against known text ranges. Use a Unicode/tab fixture for correctness and a named large SCAD file for typing and scrolling. Record whole-document copying, re-highlighting, and any highlighter size limits observed; treat a separate rope as a follow-up only if the evidence supports it.
4. **Compare against the viewer with evidence.** Prefer the native editor if it passes the checks without additional maintenance. If it does not, explain the missing behavior and cost of adapting either surface before recommending further work or a fork.

## Compatibility findings

The spike uses Rust 1.100.1 on Apple Silicon. Scadence's original Rune pin, `17da32dc`, fails dependency resolution because its patched `parley_engine` is not inherited when Rune is consumed as a Git dependency. OpenCode revision `51ce9b6a5267c90d70fcac82670e54db7005daa7` instead uses Rune `c736315a1a3552d199e91c5dae13bc91cba8a993`. A disposable Scadence copy on that pin resolved dependencies and compiled through to the shell's `El::p()` API mismatch. Aligning the Rune pin avoids that resolver blocker and gives both the shell and candidate the same Rune types.

With the pin aligned and the shell updated to `El::padding()`, `cargo build -p scadence` succeeded. Launching `target/debug/scadence` produced an on-screen 1280 × 800 macOS window (verified with Core Graphics). This verifies shell launch, not editor embedding. The scaffold still reports unused dependencies at build time and a debug accessibility warning for the unnamed text field at launch.

The candidate is `opencode-code-view` from the MIT-licensed OpenCode desktop workspace at the revision above. It shares the aligned Rune pin, but also brings in `opencode-i18n`, `opencode-kit`, `opencode-search`, and `opencode-ui`. A disposable Scadence copy added Git dependencies on the code view and UI palette and replaced the editor pane with a `CodeViewer` displaying a static SCAD snippet. No OpenCode application state was used. `cargo check -p scadence` stopped before checking the embed: `opencode-kit` pulls in `net-trust`, which calls `rustls::crypto::ring::default_provider()` while enabling only the `std` feature of `rustls`. A second disposable build explicitly enabled `rustls` 0.23's `ring` feature, with default features disabled. With that one additional manifest entry, `CARGO_PROFILE_DEV_DEBUG=0 cargo build -p scadence` succeeded and the probe opened an on-screen macOS window (verified with Core Graphics). This proves the static viewer can be linked into and launched with Scadence without OpenCode application state; it does not verify rendered text, SCAD highlighting, editing, or the cost of updating the view. No probe dependencies were added to Scadence's manifest.

### SCAD highlighting API gap

At the pinned revisions, `CodeDocState` derives its private language field from Rune Kit's built-in `lang_for_path` table, which has no SCAD mapping. The viewer paints the visible rows from its own pooled syntax chunks; no public handoff for a custom grammar or externally computed spans was found. Rune Kit's `CodeEditor`, in contrast, exposes both a language setter and a custom `Highlighter` callback. No rope-to-view editing prototype was started. The spike will now test the native editor's callback; a custom span-provider hook in the viewer remains an alternative, not part of this prototype.

### Native editor checks

- Rune headless input focused `source-editor`, replaced the buffer with `sphere(17);`, and reported the exact new text in the rendered tree. The snapshot had distinct syntax colors for the function and number.
- Pointer input at the start of the sample's second line inserted `#` before `cube`; drag-selecting `cube` and typing `ball` replaced only the selected identifier. A separate snapshot showed the sample wavy underline under `-5`.
- Scripted Rune IME preedit `かな` appeared in the rendered text, and a commit of `仮名` replaced it exactly once. This verified the widget's IME event path, not an actual macOS input-source session.
- Unicode/tab fixture: `\ttext("é漢");\tcube([10, 20, -5]);`. The snapshot located the diagnostic under `-5`; dragging across that underline and typing `7` produced `\ttext("é漢");\tcube([10, 20, 7]);` with the original Unicode and tabs intact. `cargo test --workspace` also checks UTF-8 byte ranges for SCAD highlights.

Manual macOS IME check: launch `cargo run -p scadence`, enable Japanese – Romaji in macOS Keyboard Input Sources, switch to it, and click inside the editor. Type `kana`, use Space to choose a conversion, and Return to commit. Confirm marked text appears at the caret, the candidate popup follows the insertion point, and the converted text appears once on commit. This manual check was not run.

### Large-file baseline

Fixture: BOSL2 [`shapes3d.scad`](https://github.com/BelfrySCAD/BOSL2/blob/e3d33174a6c971cccd78fd3d7913c18387b89a43/shapes3d.scad), revision `e3d33174`, 352,463 UTF-8 bytes and 6,425 lines. SHA-256: `fbd444fa0f72a855486c4a09fd620300a0c5c9c61e46bfbd072ab4ac9f78aed8`. The fixture was loaded as text, not executed or added to the repo.

Apple M4, Rust 1.100.1, unoptimized debug build, Rune headless at 1280 × 800 and a 60 Hz virtual clock. Each case ran 90 frames and included the initial paste. These are aggregate frame CPU timings, not native keystroke latencies:

| Script | Frame CPU p95 | Frames over 16.67 ms after the first | Verified result |
| --- | ---: | ---: | --- |
| Load | 2.73 ms | 1/89 | Full text in the rendered tree |
| Type at document start | 86.87 ms | 10/89 | Exactly `// spike` prepended |
| Scroll up from document end | 14.07 ms | 1/89 | Text moved 1,440 logical points; source unchanged |

The `TextEdit` model uses a contiguous `String`: insertion near the start moves the remaining text, and after invalidation the editor certifies a whole-buffer content hash. The current custom highlighter reparses the colored prefix on cache misses without an incremental tree, not the whole file. Rune bounds `highlight_with` to 128 KiB at a line ending and 32,768 ranges. For this file the byte cap alone excludes everything after byte 131,005 (about 2,300 lines). The timing does not isolate hashing, text movement, parsing, and rendering costs.

### Reproduce the baseline

1. Run `cargo build -p scadence` on macOS and download the pinned fixture above. Create a Rune script that focuses `source-editor` at 0.05 s, sends Command+A at 0.12 s, and pastes the fixture at 0.20 s. Use a `paste` event with the file text as its `text` field.
2. For the typing run, add Command+Up at 0.55 s and a `type` event for `// spike` at 0.65 s with `every: 0.04`. In a separate scroll run, add a `scroll` event at 0.90 s with `x: 400`, `y: 136`, `dy: 1440`, and `dur: 0.35` to the load-only script.
3. Run `target/debug/scadence --script script.json --frames 90 --tree tree.json --snap view.png` for each case. Compare the `/code-pane/input` text and rectangle, the final snapshots, and the reported CPU frame percentiles. The scroll script starts near the end because the paste leaves the caret there.

### Decision

Use Rune Kit's native `CodeEditor` for the next milestone; do not adopt or fork `opencode-code-view`. The viewer linked without OpenCode application state after a dependency feature fix, but a custom SCAD grammar or span provider would need adaptation before caret, selection, and IME even enter the picture. The native editor demonstrated these behaviors with public APIs and a small integration, including the diagnostic overlay. The app launched natively; the edited pixels and IME events were verified headlessly. Actual macOS input-source behavior and cross-platform behavior remain unverified.

Keep `TextEdit` for now. Large-file results are not good enough to call this a finished editor: start-of-file typing misses the frame budget and most of the fixture is beyond the current highlight cap. Profile an optimized build and address highlight coverage and scheduling before committing to a rope. Rune Kit also exposes a span-provider hook that this spike did not benchmark. A rope alone would not remove the callback cap or make parsing incremental; revisit buffer ownership only if text movement and whole-buffer hashing remain material after profiling.

## Risks / Trade-offs

- **Native model or callback performs whole-document work** → measure with the large fixture before selecting a backing buffer.
- **Missing layout or IME hooks** → identify the exact gap; use it as decision evidence rather than building a general editor framework.
- **Misleading performance results** → record the machine, fixture size, build profile, and measurement method; treat results as a baseline, not a cross-platform claim.
