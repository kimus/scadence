## 1. Solid topology and picking

- [x] 1.1 Cache welded edge adjacency, connected planar patches, and visible-feature edge geometry by preview mesh. Test a box side with coplanar triangles and disconnected coplanar surfaces.
- [x] 1.2 Hit-test visible bodies using the current viewport projection and nearest rendered depth; distinguish face and body hits and test that hidden bodies do not intercept a pick.
- [x] 1.3 Draw depth-tested neutral and selected feature edges, a cyan hover perimeter without fill, and cyan face or whole-body selection fill without showing triangle diagonals.

## 2. Selection gestures and UI

- [x] 2.1 Store a normalized per-tab selection of bodies and transient faces; synchronize Items and viewport highlighting, preserve valid body selections through rebuilds, and clear replaced mesh face references.
- [x] 2.2 Route click, Shift-click, double-click, and Shift-double-click to their agreed selection effects. Test mixed selections, same-body promotion, click versus orbit, empty-space clearing, and no stray face toggle on a double-click.
- [x] 2.3 Preserve active tool precedence and restrict existing body commands to unambiguous single-body selections without inferring operands or mutating Code or History.

## 3. Verification

- [x] 3.1 Script two-body hover and mixed selection, Items synchronization, occlusion and hidden bodies, and unchanged source after selection. Capture a viewport image with a hovered outline and selected geometry.
- [x] 3.2 Run `just check`, the new viewport selection checks, and existing viewport-action and sketch/visual-modeling regression suites.
