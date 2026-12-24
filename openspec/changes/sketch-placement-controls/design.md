## Context

The Sketch workspace currently uses bracketed text for shortcuts, prefers nearby geometry when the magnet is enabled, and otherwise rounds pointer coordinates to hundredths of a millimeter. The viewport draws an adaptive grid with fine subdivisions, but placement does not use it. Use one sketch-local grid calculation for both.

## Goals / Non-Goals

**Goals:** Discoverable shortcut badges, default-on snapping to the displayed sketch grid, predictable Shift constraints, and no loss of exact entry or linked geometry snaps.

**Non-goals:** A fixed-step override, unit preferences, guide extensions, new drawing modes, source syntax changes, and a persistent constraint solver.

## Decisions

- **Badges are UI, not part of the tool label.** Reuse one compact, dim keycap treatment for L, R, and Esc. Keep accessible action names and shortcuts, the white active icon button, and the separate dim Center subtitle.
- **Make visible minor spacing authoritative.** Derive a world-unit minor step from the adaptive grid used to render Sketch mode, before converting to render coordinates. Anchor both rendering and quantization at the sketch's local origin, including offset XY. Show the effective value (for example `Grid · 10 mm`) and an independent per-tab Grid Snap toggle, enabled by default. Zoom can change the next candidate, but never changes the first pick or committed geometry. If the fine grid is visually suppressed at a zoom threshold, use a displayed level rather than snap to invisible lines. Modeling-mode grid appearance and the geometry magnet remain independent.
- **Resolve a pointer candidate once.** Hover, click, and pointer-based Return use the same result. Without Shift, prefer an eligible existing geometry snap (including origin) when the magnet is on, then the grid when Grid Snap is on, then free placement. Preserve Line links for eligible geometry; grid-only coordinates remain literals. The grid toggle does not disable geometry snaps, and the magnet does not disable the grid.
- **Shift constrains the pointer draft, not the source.** After the first Line point, use the dominant local pointer delta to choose horizontal or vertical, and snap only the signed distance along that axis. Use a deterministic tie break. Existing geometry may win only if it already lies on the locked axis; do not project a geometry candidate and then save a link to the original point. For Center Rectangle, use the larger absolute local delta for both half-extents, rounding that shared extent when Grid Snap is enabled. A compatible geometry snap may win without breaking the square. In both cases the already placed point stays exact, even if it is off-grid. Pressing or releasing Shift changes the preview before the next placement; neither modifier state nor constraint is stored.
- **Exact input overrides pointer suggestions.** Leave typed width and height in millimeters unchanged by the grid or modifier. If both dimensions were typed and differ, preserve both. The square lock governs pointer placement, not editing numeric fields.

## Risks / Trade-offs

- If the renderer and picker choose different grid steps at a zoom boundary, the snap will appear wrong. Feed both from the same world-step calculation and test a threshold crossing.
- An off-grid start cannot both preserve its exact coordinate and satisfy a full two-axis grid intersection under Shift. Preserve the start and the direction/square; quantize only the free distance.
- Modifier, pointer, and submit events can otherwise disagree. Exercise press/release with a stationary pointer and assert that the committed result matches the preview, including on an offset plane.
