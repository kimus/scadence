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

### Check file opening and build movie export

On macOS, run the startup and native movie regression checks:

```sh
cargo build -p scadence
python3 scripts/check-command-line-open.py
python3 scripts/check-model-movie.py
```

To keep a sample movie, run:

```sh
target/debug/scadence animate examples/pegboard-movie.scadence --output target/pegboard.mp4
```

The native movie check runs both export paths with an empty `PATH` to catch
accidental dependencies on encoder tools. The older
`python3 scripts/check-pegboard-ui.py --movie` is a scripted Rune recording that
still uses FFmpeg, not native history playback.

### Check geometry export and import

From the repository root on macOS, point the acceptance check at a stock
OpenSCAD build with CLI CGAL support:

```sh
cargo build -p scadence
SCADENCE_TEST_OPENSCAD=/path/to/OpenSCAD python3 scripts/check-model-export.py
```

The check compares the STL, 3MF, and stock OpenSCAD pegboard outputs, then
reopens the native import with no source or sidecar files. Scadence runs with
an empty `PATH` in the check; stock OpenSCAD is used only to verify that the
generated `.scad` files work outside Scadence.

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

To release, update the workspace version, `Cargo.lock`, and the matching
`## <version>` heading in [CHANGELOG.md](../CHANGELOG.md). After the release
commit is merged, push its matching version tag (for example, `v0.3.0`).
Do not create the GitHub Release manually.

The [macOS release workflow](../.github/workflows/release-macos.yml) runs CI
on the tagged commit, checks the tag against the Cargo version, and builds and
verifies the Apple silicon app. GitHub Actions publishes the release with the
changelog notes and `Scadence-macOS-arm64.zip` only after those checks pass.
The archive includes dependency notices and is ad hoc signed, not notarized.
Regular branch pushes and pull requests run CI without publishing.

## Landing page

The landing page is static. Run
`python3 -m http.server 8000 --directory docs` from the repository root
and open [localhost:8000](http://localhost:8000). The pegboard model links
to the [finished example](../examples/pegboard-finished.scadence) on GitHub.
