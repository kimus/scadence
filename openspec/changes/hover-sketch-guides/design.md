## Context

`workspace/coordinates.rs` already resolves direct sketch snaps before a stateless scan for short straight-edge extensions, then falls back to the grid. The viewport has typed endpoint/midpoint markers and guide coloring. This change replaces only the guide scan; it adds transient interaction state and leaves direct snap links untouched.

## Goals / Non-Goals

**Goals:** Make hover pickup predictable, keep feedback local, and snap exactly to one guide or a crossing with no source schema changes.

**Non-goals:** Trim, Extend, persistent construction geometry, new solver relationships, and arc tangents.

## Decisions

- Keep per-placement tracking in the Sketch workspace: one hover candidate and the two most recently acquired distinct references. Use a short dwell (start at 250 ms), with a scheduled wake so a stationary cursor can pick up a target. Prefer endpoint or midpoint inside its existing hit radius; otherwise test the finite straight edge. A third distinct pickup replaces the oldest.
- A straight edge supplies two unbounded outward rays; an endpoint or midpoint supplies full horizontal and vertical lines in sketch-local axes. If both references are points, add a full line through them to the single-guide candidates, unless one of the axis guides already represents it. Keep screen-relative cursor tolerance, but do not cap reach. Render active guides in dark purple, clipped to the viewport.
- Check nearby crossings of guides from different references before the best single projection. Reject parallel or coincident pairs and crossings behind an outward ray's endpoint. Apply existing placement restrictions (such as Shift) before choosing a guide. Use a deterministic distance tie-break.
- Keep existing geometry snap dots first, then compare guide–guide and guide–line crossings before arbitrary edge and guide projections. Sketch-line intersections use the actual segment, not its imaginary extension. Grid/free placement is last. A guide candidate emits the existing literal coordinate point with transient feedback for one or two guide spans. Use the same resolver for preview and click.
- Clear tracked references and timers after point placement (including a Line chain vertex), Escape, tool or sketch changes, guide toggle off, or a source revision invalidating the geometry. Keep guide pickup independent of the Geometry Snap toggle. Limit pickup to the active sketch and active viewport placement.

## Risks / Trade-offs

- [Accidental pickup in dense sketches] → Dwell, point-before-edge selection, and a small pickup marker. Do not acquire references on unrelated UI or camera gestures.
- [Clutter or stale feedback] → Limit to two acquired references, draw only nearby guides, and clear on lifecycle transitions.
- [Crossing overrides a more useful snap] → Require proximity to the crossing itself, keep existing snap dots ahead of guides, and preserve the active tool's placement restrictions.
