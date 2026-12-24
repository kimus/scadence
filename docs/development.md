# Development

[Scadence README](../README.md) · [Modeling guide](modeling.md) · [Files and preview](files.md)

Run these commands from the repository root.

## Build locally

On macOS, you’ll need Rustup (the toolchain is pinned in `rust-toolchain.toml`), Git,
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

## macOS releases

Publishing a GitHub Release starts the [macOS release workflow](../.github/workflows/release-macos.yml).
It builds and verifies an Apple silicon app on GitHub’s `macos-latest` runner,
bundles runtime and native dependency notices, and attaches `Scadence-macOS-arm64.zip` to that release. Regular pushes
and pull requests run CI checks but do not package a release. The archive is
ad hoc signed, not notarized.

## Landing page

The landing page is static. Run
`python3 -m http.server 8000 --directory docs` from the repository root
and open [localhost:8000](http://localhost:8000). The pegboard model links
to the [finished example](../examples/pegboard-finished.scadence) on GitHub.
