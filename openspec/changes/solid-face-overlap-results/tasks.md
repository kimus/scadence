## 1. Candidate geometry and source outputs

- [x] 1.1 Resolve the in-place resized candidate independently of result selection. Filter other visible current bodies by bounds and evaluate actual positive-volume overlap with the existing geometry engine. Distinguish no overlap, one neighbor, and several neighbors.
- [x] 1.2 Add source-backed Union and explicit neighbor consumption when needed for the overlap Intersect result. Preserve standalone Boolean defaults, existing saved slab syntax, and the resized body's identity. Generate a resize-only edit or a resize plus explicit Boolean operands before `view(...)`.

## 2. Native draft and result group

- [x] 2.1 Integrate overlap and result preview with the existing asynchronous draft revision guards. Keep neighbor behavior consistent with the preview, discard stale results, and prevent confirmation while the current candidate is unknown or invalid.
- [x] 2.2 Reuse the compact distance widget. Replace the always-visible result controls with accessible New Body / Union / Intersect / Subtract segments for one overlap, show the affected neighbor, and explain multiple overlaps without guessing at a Boolean target.
- [x] 2.3 Confirm the previewed geometry as one undoable edit with Enter, Tab, or an outside click; keep Escape cancellation and the behavior of direct arrow and distance interactions.

## 3. Verification

- [x] 3.1 Test no contact, touch without shared material, bounds-only overlap, positive-volume overlap, and multiple neighbors. Test all four results, signed inward/outward movement, neighbor consumption and preservation, identity, reopen, and Undo.
- [x] 3.2 Add a native draft flow for group visibility and defaults, changing modes, confirmation, and stale overlap rejection. Update documentation and run `just check`, the new overlap flow, and the solid-face, viewport-action, and visual-modeling regressions.
