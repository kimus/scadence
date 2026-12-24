## 1. Solver compatibility gate

- [ ] 1.1 Model the bracket, contradictory offsets, one redundant relation, and one tangent arc as small solver fixtures. Compare candidate in-process solver behavior, diagnostics, repeatability, and interactive latency on Apple silicon; review licensing and packaging.
- [ ] 1.2 Record the solver decision and supported operand pairs. Stop for scope review if the acceptance cases or redistribution requirements cannot be met.

## 2. Source and geometry

- [ ] 2.1 Add keyed circle/center-defined arc entities and optional keyed constraints and driving expressions. Test parsing, source edits, invalid or ambiguous references, and unchanged legacy models.
- [ ] 2.2 Solve in local coordinates before extracting sketch topology. Add regression tests for compatible redundancy, conflicting dimensions, stable arc side, repeatability after reopen, and deterministic remaining freedom across practical scales.
- [ ] 2.3 Feed solved geometry to preview, picking, and its dependent Extrude. Test simultaneous valid and blocked features and tab/revision gating for stale results.

## 3. Native sketch workflow

- [ ] 3.1 Add minimal Circle and center-defined Arc tools, contextual constraint actions, and a Sketch constraint list with selection highlighting and accessible status.
- [ ] 3.2 Add driving-dimension editing using the existing form and expression conventions. Verify valid draft apply, invalid draft cancellation/repair, one Undo, and live parameter propagation.

## 4. Acceptance

- [ ] 4.1 Add a native bracket flow that creates constrained holes, changes width in Parameters, verifies both offsets and equal radii, and saves, reopens, and rebuilds the extrusion.
- [ ] 4.2 Add native conflict/repair and tangent-arc fixtures. Verify the last good preview is stale when appropriate and no broken reference silently retargets.
- [ ] 4.3 Run `just check`, the new native flows, and existing sketch, sketch-face, world-plane, and UI-only pegboard checks. Document the first supported relation set and what remains deferred.
