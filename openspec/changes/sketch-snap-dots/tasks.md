## 1. Sketch geometry and source

- [x] 1.1 Derive typed endpoint, corner, midpoint, center, and crossing sites from evaluated sketch geometry. Coalesce coincident sites with deterministic priority.
- [x] 1.2 Parse and resolve linked centers and unique curve intersections. Reuse edge references for endpoints and midpoints. Cover resize, reopen, missing or ambiguous links, and fixed-coordinate snaps for multiple crossings.

## 2. Viewport snapping

- [x] 2.1 Draw the four marker shapes on the active visible sketch, with fixed screen sizing and type-specific hover feedback. Preserve direct sketch-region picks and unfilled open paths.
- [x] 2.2 Integrate deterministic screen-space marker picking into Line placement, sharing the hover and click result and retaining the existing curve and free placement fallback.

- [x] 2.3 Add the default-on viewport magnet toggle, including mid-placement toggling, free placement when off, and restored markers and snapping when turned back on.

## 3. Verification

- [x] 3.1 Add a scripted overlapping-sketch regression for marker appearance, hover and placement, default-on and on/off behavior, link persistence, open paths, and unchanged region picks. Document the four markers and run `just check`, sketch-face and viewport action regressions.
