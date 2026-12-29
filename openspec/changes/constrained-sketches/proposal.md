## Why

Scadence can snap to and link sketch geometry, but it does not yet solve a set of saved constraints together. A mounting bracket should retain its design intent when a driving dimension changes, without redrawing the profile or moving both holes by hand.

## What Changes

- Add source-backed constraints for lines, circles, and a center-defined circular arc. Start with fixed point, coincidence, horizontal/vertical, parallel/perpendicular, concentric, equal length/radius, and line-to-arc tangency.
- Add driving length, horizontal/vertical point offsets, and radius dimensions. Dimensions can be literals or expressions referencing existing model parameters.
- Add contextual constraint editing in Sketch, with geometry highlighting and explicit under-constrained, fully constrained, redundant, and conflicting feedback. Under-constrained but valid sketches remain usable.
- Keep existing `.scadence` files, sketch links, snapping, pegboard workflow, and `.scad` preview compatible. New constraints are explicit; snapping does not silently add solver constraints.
- Defer angle dimensions, general point-on-object, symmetry, arbitrary tangency, splines, Revolve, and additional sketch tools beyond the minimal Circle and Arc needed here.

## Capabilities

### New Capabilities

- `constrained-sketches`: editable sketch relationships and dimensions, solved local geometry, diagnostics, and stable downstream rebuilding.

### Modified Capabilities

None. This adds an optional constraint set without removing current sketch behavior.

## Impact

Touches `.scadence` parsing/evaluation and sketch topology in `crates/openscad`, the Sketch workspace and Parameters interactions in `crates/app`, and native and model-level tests. A small solver compatibility gate is required before choosing a dependency; no geometry-engine replacement or runtime helper is implied.
