# Development

[Scadence README](../README.md) · [Modeling guide](modeling.md) · [Files and preview](files.md)

Run these commands from the repository root.

## Build locally

On macOS, you’ll need Rustup (the toolchain is pinned in `rust-toolchain.toml`), Git,
CMake, a C++ compiler for OpenRSCAD's build-time Manifold dependency, and
[`just`](https://github.com/casey/just).

[SolidCraft](solidcraft-spike.md) is linked by default. Allow extra build space, or use `cargo run --locked -p scadence --no-default-features` for an OpenRSCAD-only build.

```sh
just dev    # Launch Scadence
just test   # Run workspace tests
just snap   # Write a headless snapshot to target/scadence.png
just check  # Check formatting, lint, and tests
```

`just bundle` builds a local `target/Scadence.app` with its Finder and Dock
icon (requires `jq`). The bundle isn't notarized or prepared for distribution. To regenerate
the icon from the [SVG logo](../assets/scadence-logo.svg) on macOS:

```sh
sips -s format png -z 1024 1024 assets/scadence-logo.svg --out crates/app/assets/scadence.png
```

### Headless UI tests

Run `cargo test --locked -p scadence --test headless_ui` on macOS. These Rust
integration tests drive the real app through Rune's headless input scripts and
assert on its JSON element tree. They cover startup, constrained sketches,
Trim/Extend/Delete, Subtract/Intersect, angled face and edge picks,
face-reference repair, and building a pegboard from scratch.

CI and `just check` lint the workspace and all test targets with
`cargo clippy --locked --workspace --all-targets -- -D warnings`. The GPU UI
scenarios run on macOS and are compiled but skipped on other platforms until
their headless backends are verified.

### Check build movie export

The workspace tests cover native movie encoding and replay. To export a sample
movie from the command line on macOS, run:

```sh
cargo run --locked -p scadence -- animate examples/pegboard-movie.scadence --output target/pegboard.mp4
```

To record the scripted pegboard UI test instead, pass a new output directory
and keep FFmpeg on `PATH`:

```sh
SCADENCE_PEGBOARD_OUTPUT=target/pegboard-recording \
  cargo test --locked -p scadence --test headless_ui pegboard_from_blank_document -- --nocapture
```

This saves the model, screenshot, and Rune recording. It is not native History
playback.

### Check geometry export and import

The workspace tests cover STL, 3MF, and native model exchange. To also check
that a stock OpenSCAD build with CLI CGAL support can render the exported
pegboard, run:

```sh
SCADENCE_TEST_OPENSCAD=/path/to/OpenSCAD \
  cargo test --locked -p scadence stock_openscad_renders_the_finished_pegboard -- --ignored
```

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

Merge the release changes into `main`, then create and publish a GitHub Release
with a new `MAJOR.MINOR.PATCH` tag targeting `main`. For example, use `0.4.0`
for both the tag and release title, without a `v` prefix. Write the release
notes in GitHub; you do not need to bump `Cargo.toml` or
`Cargo.lock` just to publish a release.

The [macOS release workflow](../.github/workflows/release-macos.yml) checks that
the tagged commit is on `main`, runs CI, and stamps the build with the release
tag's version. That version appears in **About Scadence** in the bundled app.
After building and verifying the Apple silicon app, Actions attaches
`Scadence-macOS-arm64.zip` to the same GitHub Release. The archive is not
available until the workflow finishes. It includes dependency notices and is
ad hoc signed, not notarized. Pushing a tag alone does not build a release.

## Landing page

The landing page is static. Open `docs/index.html` in your browser. The
pegboard model links to the [finished example](../examples/pegboard-finished.scadence)
on GitHub.
