# Roadmap

## Platforms

macOS is first. Windows, Linux, iOS, and Android are planned; builds for
those platforms are not available today.

## Milestone 1 — edit to preview

- Native Rune application shell
- Editable multi-line SCAD document
- Native File menu, Save As, and a project file tree
- Debounced live preview using the in-process OpenRSCAD engine
- Display diagnostics and a mesh in an interactive viewport
- Headless Rune snapshot in CI

## Milestone 2 — project editor

- Multi-file tabs with per-tab unsaved edits and editor position
- Re-render models when an included file is saved
- `include` and `use` dependency tracking
- Tree-sitter OpenSCAD highlighting
- OpenSCAD language-server integration
- Search, formatting, completion and definition navigation
- Render cache and cancellation

## Milestone 3 — CAD workflow

- OpenSCAD Customizer-compatible controls
- Perspective and orthographic cameras
- Solid, wireframe and section modes
- Bounding-box and measurement tools
- STL, 3MF, SVG and DXF export

## Later

- AI-assisted edits with diff review and rollback
- Agent tools for diagnostics, rendering and viewport capture
- Optional browser build using OpenRSCAD WASM

