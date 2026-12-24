# Scadence implementation plan

> Historical planning handoff: the external OpenSCAD CLI and STL preview
> assumptions below were superseded by the in-process OpenRSCAD backend.
> See [architecture notes](architecture.md) for the current design.

This file is the historical handoff for continuing Scadence from the repository root.

At the start of the new chat, ask the agent to read this file, inspect the
repository, verify the current Rune API and continue with Milestone 0.

## Product definition

**Scadence** is a fast, native OpenSCAD studio built with Rust and Rune.

The initial product is a desktop application for editing existing OpenSCAD
projects. It should provide a modern code editor, project files, diagnostics,
an interactive 3D preview and OpenSCAD Customizer controls without Electron,
React or an embedded web application.

The first supported platform is macOS. The architecture must remain suitable
for Windows and Linux.

## Repository identity

```text
Product:     Scadence
Repository:  https://github.com/kimus/scadence
Binary:      scadence
License:     MIT
```

Do not use the name `rscad`. An unrelated active Rust CAD application already
uses RSCAD, `rscad_gui`, `rscad_engine` and `docs.rscad.dev`.

## Decisions already made

1. Use Rune for the native application shell and GPU-rendered interface.
2. Pin every Rune dependency to one exact Git revision because Rune is
   pre-release.
3. Use the official OpenSCAD executable as the authoritative compiler and
   geometry engine for the first release.
4. Do not attempt to reimplement the OpenSCAD language or CSG engine initially.
5. Keep non-UI crates independent of Rune where practical.
6. Use a latest-request-wins background render pipeline.
7. Prefer `just` over a Makefile.
8. Build desktop-first. Browser/OpenSCAD-WASM support is a later option.
9. Add AI only after editing, compilation and preview are dependable.

## Relevant upstream work

### Rune

- Repository: <https://github.com/anomalyco/rune>
- Start with `examples/hello`, `examples/README.md` and
  `crates/rune/README.md`.
- Rune includes `TextEdit`, native IME support, undo, multi-caret editing,
  virtual rows, headless screenshots, element-tree dumps and scripted input.
- Recent Rune development also refers to a higher-level `CodeEditor`. Inspect
  the current pinned source before designing a new editor abstraction.
- Use Rune's custom compositor/effect integration for the eventual 3D viewport.
- Verify the selected Rune revision rather than blindly retaining the current
  provisional pin.

### OpenCode desktop

- Current repository: <https://github.com/anomalyco/opencode>
- The old <https://github.com/anomalyco/opencode-rune> repository is archived.
- Relevant path: `packages/desktop/crates/opencode-code-view`.
- It contains virtualized syntax-highlighted code and diff viewers, line
  gutters, large-file protections and background highlighting.
- Treat it as implementation reference or an extractable dependency. Confirm
  whether the current crate is editable; its documented primary role is code
  and diff viewing.

### OpenSCAD language tooling

- Parser: <https://github.com/openscad/tree-sitter-openscad>
- LSP: <https://github.com/Leathong/openscad-LSP>
- OpenSCAD: <https://github.com/openscad/openscad>
- Official web playground:
  <https://github.com/openscad/openscad-playground>

### Comparable applications

- OpenSCAD Studio:
  <https://github.com/zacharyfmarion/openscad-studio>
- SynapsCAD: <https://github.com/timschmidt/synaps-cad>
- ratscad: <https://github.com/qewer33/ratscad>
- Skald: <https://github.com/ovmi-digital/skald>

OpenSCAD Studio is the closest product reference. SynapsCAD is useful as an
all-Rust CAD application. ratscad is useful for its debounced OpenSCAD worker,
binary STL streaming and per-document render cache.

## Proposed workspace

```text
scadence/
├── crates/
│   ├── app/          Rune application and composition root
│   ├── editor/       editable document and editor-facing state
│   ├── language/     syntax, diagnostics and LSP integration
│   ├── openscad/     executable discovery and render process
│   ├── viewport/     mesh data, camera and GPU rendering
│   └── workspace/    projects, files, tabs and lifecycle
├── .github/workflows/ci.yml
├── docs/
│   ├── architecture.md
│   ├── modeling-workflow.md
│   ├── plan.md
│   └── roadmap.md
├── README.md
└── justfile
```

The initial scaffold for these paths has been created, but it has not yet been
compiled because Rust/Cargo was unavailable in the originating ChatGPT
sandbox. Treat the code as a starting point, not as verified Rune API usage.

## Runtime architecture

```text
Rune application
  ├── workspace and tab state
  ├── SCAD code editor
  │    ├── Rune CodeEditor/TextEdit
  │    ├── tree-sitter-openscad
  │    └── openscad-LSP
  ├── render coordinator
  │    └── OpenSCAD child process
  │         ├── stdout/stderr diagnostics
  │         └── STL or 3MF preview artifact
  └── Rune custom compositor
       └── interactive 3D viewport
```

### Render lifecycle

1. An edit increments the active document revision.
2. Rendering is debounced for approximately 250–400 ms.
3. A new request cancels or supersedes an older request.
4. OpenSCAD runs off the UI thread.
5. Diagnostics are parsed and associated with the source revision.
6. A preview artifact is decoded into a mesh.
7. Results are accepted only if their revision is still current.
8. The previous valid mesh remains visible while a new render is running.

## Milestone 0 — validate the foundation

Goal: establish that the selected dependencies and architectural boundaries
work before building features.

- [x] Place the scaffold in the Scadence repository.
- [x] Initialize Git with the `main` branch.
- [ ] Create the public `kimus/scadence` GitHub repository.
- [ ] Install or select a current stable Rust toolchain.
- [ ] Inspect Rune's current `dev` revision and choose an exact pin.
- [ ] Run `cargo fmt`, `cargo check`, `cargo clippy` and tests.
- [ ] Correct the provisional Rune shell until it compiles.
- [ ] Launch the app on macOS.
- [ ] Produce a headless Rune PNG snapshot.
- [ ] Add the snapshot smoke test to CI if practical.

Exit criterion: a reproducible native window with project, editor and preview
panes, plus a green CI build.

## Milestone 1 — edit to preview

Goal: open a SCAD file, change it and see the updated model.

- [ ] Detect OpenSCAD in common macOS locations and on `PATH`.
- [ ] Provide an explicit executable override in settings.
- [ ] Open and save a `.scad` document.
- [ ] Use Rune's current code-editor primitive where possible.
- [ ] Add revision and dirty-state tracking.
- [ ] Implement a cancellable, debounced render coordinator.
- [ ] Generate a binary STL preview using the official OpenSCAD process.
- [ ] Parse binary STL into indexed mesh data.
- [ ] Render the mesh in a Rune custom GPU pass.
- [ ] Implement orbit, pan, zoom and fit-to-model.
- [ ] Show render progress and raw compiler errors.

Exit criterion: a reliable edit → compile → interactive preview loop using a
real `.scad` file.

## Milestone 2 — project editor

- [ ] Folder/project opening.
- [ ] File tree and multiple tabs.
- [ ] Atomic save and external-change detection.
- [ ] `include` and `use` dependency tracking.
- [ ] Tree-sitter OpenSCAD syntax highlighting.
- [ ] Compiler diagnostics with clickable line/column locations.
- [ ] Integrate `openscad-LSP` over stdio.
- [ ] Completion, hover, signatures and go-to-definition.
- [ ] Search/replace and formatting.
- [ ] Render cache keyed by source, parameters and dependencies.

## Milestone 3 — CAD workflow

- [ ] OpenSCAD Customizer-compatible parameter extraction.
- [ ] Numeric fields, sliders, booleans, choices and vector controls.
- [ ] Perspective and orthographic cameras.
- [ ] Standard front/back/left/right/top/bottom/isometric views.
- [ ] Solid, wireframe and x-ray rendering.
- [ ] Grid, origin and XYZ axes.
- [ ] Bounding-box dimensions and point-to-point measurement.
- [ ] Section/clipping plane.
- [ ] STL, 3MF, PNG, SVG and DXF export.

## Milestone 4 — agent assistance

Only start this after the editor and renderer are stable.

- [ ] Provider-neutral AI chat with optional local endpoints.
- [ ] Structured source patching rather than full-buffer replacement.
- [ ] Automatic checkpoint before every AI edit.
- [ ] Diff review, accept/reject and rollback.
- [ ] Tools for reading files, rendering, diagnostics and screenshots.
- [ ] Optional local MCP server for external agents.

The desired validation loop is:

```text
request → patch → compile → inspect diagnostics → inspect preview → refine
```

## Technical risks

### Rune API stability

Rune is pre-release. Pin one revision, isolate Rune-specific code in the app
and viewport crates, and only upgrade intentionally.

### Code editor scope

First verify Rune's current `CodeEditor`. If it meets the needs, use it rather
than creating a rope-backed editor immediately. If large-file performance is
insufficient, investigate `opencode-code-view` and a rope-based document model.

### Geometry preview fidelity

STL is sufficient for the first interactive preview but loses colour,
transparency and part structure. Evaluate 3MF or a richer OpenSCAD preview
format after the basic viewport works.

### Render latency

Use debounce, cancellation, content hashes, dependency-aware caching and a
lower-quality preview mode. Never block the Rune UI thread on OpenSCAD.

### Licensing

The application scaffold is MIT. OpenSCAD itself is GPL-2.0. Calling a
separately installed executable and bundling/distributing OpenSCAD are
different packaging situations. Review licensing before bundling OpenSCAD or
OpenSCAD-WASM with a release.

## Verification expectations

For every milestone:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Also run the real application and use Rune's headless tooling to inspect a PNG
and element tree. For the render pipeline, test at least:

- a simple cube;
- a syntax error;
- an `include` from the project;
- a missing include;
- a model with Unicode text/path names;
- a slow render superseded by a newer edit;
- an empty or invalid mesh.

## Instructions for the next chat

Use this opening request:

> Continue building Scadence from `docs/plan.md`. First inspect the repository and
> current Git status, verify the Rune pin and compile the existing scaffold.
> Complete Milestone 0, including a running macOS window and checks, before
> starting the OpenSCAD render pipeline.

Do not restart the product research unless a dependency has materially
changed. Preserve the crate boundaries unless compilation or an upstream API
provides a concrete reason to revise them.

