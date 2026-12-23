## Context

Line placement projects the pointer to the active sketch, asks its topology for the nearest endpoint or point on a curve, and stores a linked endpoint as `{ edge, t }`. The topology already evaluates drawing curves and computes crossings for face picking. Sketch outlines and snap feedback share the viewport projection with the camera.

## Goals / Non-Goals

**Goals:** Make exact points discoverable, distinguish the snap types by shape as well as color, and preserve links where the geometry supplies a stable reference. Show the markers without changing the existing blue/orange region interaction.

**Non-goals:** A general constraint solver, cursor snapping to solids or across sketches, new drawing primitives, persistent references to a branch of a two-intersection curve pair, and units or grid controls.

## Decisions

- **Derive markers from the evaluated active sketch.** Use endpoint/corner rings, pink midpoint squares, filled center dots, and intersection crosses. Generate midpoints at half the original curve length, not halfway along its screen projection or an arbitrary tessellation segment. Include drawing centers for rectangles and slots and centers of circular arcs. Reuse actual curve crossings, not crossings in projection. Coalesce coincident sites, preferring endpoint/corner, then intersection, midpoint, and center where they occupy the same position.
- **Use a viewport magnet toggle.** Snap starts on in each new or reopened model tab and the setting stays with the tab while it is open. The button exposes its on/off state and stays available during Line placement. Turning it off immediately hides markers, clears snap feedback, and bypasses both marker and curve snaps for later clicks. It does not edit source, move the camera, invalidate an already placed first endpoint, or change the grid. A Units & Grid popover is a separate follow-up.
- **Keep overlay and hit testing separate outside placement.** Show subtle, fixed-screen-size marks on the visible active sketch. During Line placement, compare projected distances using the existing seven-point snap band; marked sites win within that band, otherwise keep nearest-curve snap and free placement. Use the same candidate for hover and click. Brighten only the candidate and show its type. Do not pan or refit the camera. Outside placement, the marks do not consume pointer events.
- **Persist minimal source references.** Reuse `{ edge: "outline.left", t: 0.5 }` for midpoint and the existing endpoint parameters for corners. Add `{ center: "outline" }` for a drawing center and `{ center: "opening.end" }` for an arc center. Use `{ intersection: ["outline.left", "opening.end"] }` only when the pair has one distinct crossing. Resolve against earlier drawings in the same sketch. If a link becomes missing or ambiguous, diagnose it rather than switching branches. When a pair already has multiple crossings, offer the exact snap as a fixed coordinate and show **Intersection (fixed)**, so it is clear it will not follow resizing.

## Risks / Trade-offs

- Crowded points could make snaps unpredictable → use stable tie-breaking, coalesce coincident points, and show the actual winner on hover.
- Rendering could generate a different coordinate than the tool commits → use one evaluated marker and one pick routine for both.
- Intersections can disappear or split on an edit → test diagnostic and recovery behavior, preserving existing face-path and source-span semantics.
