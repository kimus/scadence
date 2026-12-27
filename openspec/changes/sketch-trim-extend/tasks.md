## 1. Sketch edits

- [x] 1.1 Resolve finite line and arc crossings for Trim and forward-ray crossings for Extend. Test interior cuts, endpoint selection, duplicate hits, tangencies, collinear overlap, and opposing rays.
- [x] 1.2 Prepare source edits that preserve unchanged endpoints, keys, and metadata. Guard linked endpoints and downstream face paths against silent retargeting. Test dependent links, splits, and a no-op on stale or ambiguous candidates.
- [x] 1.3 Add armed Sketch toolbar tools with `T` for Trim, a shared hover/click preview resolver, non-blocking refusal hints, and one undoable edit per click.

## 2. Verification and documentation

- [x] 2.1 Run a native regression that closes an undershot corner and removes an overshoot, then extrudes the resulting region. Cover split Trim, Undo, Escape, rectangle and slot boundaries, and a refused dependent edit.
- [x] 2.2 Rerun `just check`, sketch guides, and sketch-face reference regressions. Document tool behavior and distinguish temporary guides from actual boundaries.
