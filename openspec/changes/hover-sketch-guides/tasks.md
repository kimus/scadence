## 1. Hover pickup and placement

- [x] 1.1 Add dwell-based straight-edge, endpoint, and midpoint pickup to the active sketch placement, with a scheduled wake, a two-reference limit, and reset on placement, cancellation, tool/sketch changes, and invalidation.
- [x] 1.2 Resolve unbounded line continuations, axis guides, two-point angled guides, and guide–guide and guide–line crossings in the shared preview/commit snap path. Preserve placement restrictions and snap-dot and guide-crossing priority; commit guide positions as literal coordinates.
- [x] 1.3 Show acquired reference markers and only the active guide stroke or pair, retaining independent settings and guides off by default.

## 2. Verification and documentation

- [x] 2.1 Test dwell and reset behavior, unbounded reach and viewport clipping, duplicate or parallel references, priority, and constraint filtering in focused tests.
- [x] 2.2 Extend the native guide regression for quick pass versus pickup, a diagonal continuation, guide–guide and guide–line crossings, a two-point angled guide, literal saved coordinates, and clearing on the next placement and when toggled off. Rerun direct-snap regression and `just check`.
- [x] 2.3 Update `docs/modeling.md` and `docs/modeling-workflow.md` to explain pickup, crossing, reset behavior, and distinction from editing geometry.
