# Sketch solver evaluation

Run from the repository root on Apple silicon:

```sh
cargo run --release --locked \
  --manifest-path openspec/changes/constrained-sketches/evaluation/Cargo.toml \
  --target-dir target/sketch-solver-evaluation
```

This standalone workspace is not an app dependency. Both candidates receive the same bracket, duplicate/conflicting offsets, and tangent-arc fixtures. The bracket grows from 60 mm to 84 mm; both 4 mm-radius holes keep their 12 mm edge and 15 mm bottom offsets. The tangent arc changes from radius 5 to 8, remains on the original side, and touches the same line. The probe also checks constraint IDs and compares 20 cold solves of the bracket and tangent arc.

## Result

Apple silicon/macOS, optimized build, 250 bracket solves; timings include fixture translation, API calls, and result conversion. These numbers characterize these small fixtures only, not viewport performance. The ACS path includes its structured JSON entry point, so the timings are not a comparison of the bare numerical algorithms.

| Candidate | Bracket, tangent, redundancy, conflict IDs, repeated output | Median / p95 | Distribution |
| --- | --- | --- | --- |
| `sketch-solver` 0.1.0 | Pass | 25 / 34 μs | MIT or Apache-2.0; one runtime dependency (`libm` 0.2.16, MIT) |
| `acs-solver` 0.1.19 | Pass | 147 / 209 μs | MIT candidate, with a larger Rust dependency graph including `nalgebra` and `wasm-bindgen` even for the tested native build |

## Decision

Use `sketch-solver` 0.1.0 behind the bounded in-process adapter in the next implementation PR. The fixtures pass, it exposes residuals, degrees of freedom, invalid orientation changes and source IDs without requiring a serialization layer, and its small dependency tree fits Scadence's distribution. Add its and `libm`'s applicable notices to the release audit when integrating. The crate is early-stage: the published package includes tests and CI but there is little downstream adoption, so keep the pin, guard input size and cancellation, and make the Scadence fixtures authoritative for upgrades. ACS is a viable fallback if more mature curve support becomes necessary. SolveSpace was screened out for this pass; its GPL licensing is not the permissively licensed in-process distribution path planned here.

Initial adapter operand pairs (no automatic inference or CAD topology references):

| Relation | Operand mapping |
| --- | --- |
| Fixed / Coincident | Sketch point; point–point |
| Horizontal / Vertical | Line or two points |
| Parallel / Perpendicular / equal length | Two lines |
| Concentric / equal radius | Two circle or arc centers via point coincidence / two circular curves via equal radius |
| Tangent | Line–circular arc; verify contact on the finite entities and reject side/sweep flips |
| Driving dimensions | Length on line; signed horizontal/vertical offsets between points; radius on circle/arc |

The fixture results validate the selected bracket, arc, and diagnostic workflows, not the complete mapping. The integration tasks still owe per-operand model tests, explicit invalid-geometry handling, downstream Extrude rebuild, and native UI checks.
