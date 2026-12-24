# Development

[Scadence README](../README.md) · [Modeling guide](modeling.md) · [Files and preview](files.md)

Run these commands from the repository root.

## Build locally on macOS

You'll need Rustup (the toolchain is pinned in `rust-toolchain.toml`), Git,
CMake, a C++ compiler for OpenRSCAD's build-time Manifold dependency, and
[`just`](https://github.com/casey/just).

```sh
just dev    # Launch Scadence
just test   # Run workspace tests
just snap   # Write a headless snapshot to target/scadence.png
just check  # Check formatting, lint, and tests
```

`just bundle` builds a local `target/Scadence.app` with its Finder and Dock
icon. The bundle isn't notarized or prepared for distribution. To regenerate
the icon from the [SVG logo](../assets/scadence-logo.svg) on macOS:

```sh
sips -s format png -z 1024 1024 assets/scadence-logo.svg --out crates/app/assets/scadence.png
```

After building the app on macOS, run `python3 scripts/check-visual-model.py`
for the scripted round-trip check and `target/visual-modeling.png` snapshot.

Rune is pre-release, so its Git dependency is pinned to one revision.

## Architecture

| Crate | Responsibility |
| --- | --- |
| `scadence` | Native Rune application and modeling UI |
| `scadence-editor` | Document and editor state |
| `scadence-language` | Syntax and diagnostics |
| `scadence-openscad` | Scadence language lowering and in-process OpenRSCAD rendering |
| `scadence-viewport` | Mesh data and STL input |
| `scadence-workspace` | Project folders and file handling |

See the [modeling workflow](modeling-workflow.md) for interaction design,
[architecture notes](architecture.md) for the code structure, the
[implementation plan](plan.md) for the original handoff, and the
[roadmap](roadmap.md) for longer-term plans.

## Landing page

The landing page is static and needs no build step. From the repository root,
run `python3 -m http.server 8000 --directory docs` and open
[localhost:8000](http://localhost:8000) for a local preview. The downloadable
[pegboard](examples/pegboard-finished.scadence) is a copy of the
[finished example](../.data/example/pegboard-finished.scadence).
