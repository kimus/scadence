<img src="assets/scadence-logo.svg" width="112" height="112" alt="">

# Scadence

**Native CAD for quick direct modeling and editable history.**

Sketch and shape parts in the viewport, revise step properties in History,
or edit the same model in the **Scadence language**. Pull a face now, then
change its distance or expression later. The viewport, History, and Code
all work on one editable `.scadence` file.

**Built in Rust with Rune. No Electron, no webview.** macOS first; Windows,
Linux, iOS, and Android are on the [roadmap](docs/roadmap.md).

![Scadence showing the finished pegboard with the History drawer open on the chamfer for 50 slot rims](docs/assets/pegboard-history.png)

*The [finished pegboard](examples/pegboard-finished.scadence) is a
200 × 200 mm panel with 50 staggered slots. It was built in the viewport,
including one bevel operation for all 50 front openings.*

The pegboard and viewport screenshots show the current development workflow.
Some pictured operations aren’t available in the default branch yet.

## Download

[macOS downloads](https://github.com/kimus/scadence/releases) are attached to
published releases as Apple silicon ZIP archives. Release builds are ad hoc
signed, not notarized. If there are no releases yet, build locally below.

## Try a model

Open the [finished pegboard](examples/pegboard-finished.scadence) and
expand a step in **History**, or open **Code** to see how the model is written.
In the [parametric pegboard](examples/skadis-pegboard.scadence), change
**Slots per row** from 5 to 6 in **Parameters** to grow it from 50 to 60 slots.

To start from scratch, choose **File → New**, then **Sketch**. Draw a closed
profile, exit Sketching, select the region, and choose **Extrude**.

## Build locally

On macOS, install Rustup, Git, CMake, a C++ compiler, and [`just`](https://github.com/casey/just).
From the repository root:

```sh
just dev
```

See the [development guide](docs/development.md) for tests, screenshots, and
the local app bundle.

## Documentation

- [Modeling guide](docs/modeling.md) — viewport tools, History, and the Scadence language.
- [Files and preview](docs/files.md) — native `.scadence` models and live OpenSCAD preview.
- [Development](docs/development.md) — build requirements, checks, and architecture.

Scadence opens `.scad` files without a separate OpenSCAD installation.
Viewport modeling and editable History use the native `.scadence` format.

## License

Scadence's source and original assets are licensed under the [MIT License](LICENSE).
Dependencies retain their own licenses, including Rune ([third-party notices](https://github.com/anomalyco/rune/blob/32ca207562f0f043d00773373f914f389ac7dc34/THIRD_PARTY_NOTICES.md)),
OpenRSCAD (MIT or Apache-2.0), and `manifold-rust` (Apache-2.0). Before distributing
compiled builds, include the applicable dependency license texts, copyright
notices, and asset notices for the chosen platform and features.
