## Context

`crates/app/src/modeling.rs` currently keeps one selected item ID in `ModelUi`; that value drives Items and tool eligibility. `preview.rs` renders separate meshes keyed by stable model body ID and uses the selected item ID to apply a cyan tint. `Projection` already defines the orthographic viewport transform. `main.rs` handles pointer presses, sketch face selection, placement, and orbit in the same viewport. Preview meshes provide triangle positions and indices, not stable CAD surface identities.

## Goals / Non-Goals

**Goals:** Pick and highlight visible planar faces and whole bodies directly in the viewport; mix their selection with Shift; use visible feature edges rather than raw triangle wireframes; keep Items and the action rail consistent.

**Non-Goals:** Stable solid face references in Code, guaranteed feature boundaries on smoothly blended surfaces, arbitrary curved-face selection, direct face movement or extrusion, mixed-selection Boolean or bulk editing, and changes to sketch face authoring or ordinary `.scad` preview interaction.

## Decisions

- **Cache view-only topology per mesh.** Build edge adjacency from welded geometric vertices with a small tolerance. Group adjacent coplanar triangles into planar patches; identify connected patch perimeters and exclude shared coplanar diagonals from overlays. Draw visible patch boundaries and geometric creases without exposing all triangles on a curved surface. Box and simple planar-solid faces are the reference cases; a mesh-derived patch is not a promise of CAD feature identity for freeform solids. Rebuild cached topology only when its mesh changes, not when a selection changes.
- **Use frontmost visible depth.** Pick the nearest triangle under the pointer with the same ortho transform and depth order used to render the scene. Hidden bodies are absent from hit testing. Do not select through a visible occluder even when its front surface cannot supply an eligible face. Render face fill and feature lines with depth testing and a small bias or equivalent overlay depth policy to avoid z-fighting. Use a dark neutral edge on unselected geometry and cyan for selected edges and the hover perimeter.
- **Treat single and double clicks as distinct intents.** Reuse the native pointer gesture and modifier information; coordinate recognition so a Shift-double-click is a body add with no leftover face toggle. Geometric drags remain orbit gestures. Only idle viewport clicks enter solid selection; existing sketch, placement, and Extrude modes have precedence. Escape cancels an active tool first, otherwise it clears the selection.
- **Keep a single transient selection per tab.** Keep whole bodies by stable item ID and planar faces by body ID plus a patch reference valid only for the current mesh. A body selection subsumes its member face selections; toggling a face already covered by a selected body does not create a redundant member. Reflect exact whole-body selections in Items, with plain click replacing and Shift-click toggling. Preserve whole-body IDs across rebuilds where still current; invalidate face references when their mesh is replaced rather than remapping by order or location. Do not persist selection in source or session metadata.
- **Do not reinterpret tool inputs.** Show existing single-body actions only for an unambiguous single eligible body. Split and Boolean operations still ask for their required inputs explicitly. A face or mixed selection does not itself call an operation or write a History step.

## Risks / Trade-offs

- Immediate single-click selection can race a later double-click → group or reconcile the gestures with the original selection state, and test that modifier gestures never toggle a stray face.
- A render mesh has duplicated vertices and tessellated curves → weld only for adjacency, verify connected groups and boundary edges on boxes, and do not claim stable CAD topology.
- Picking or generating edges on every pointer event could be expensive → reuse mesh topology, keep a cheap initial bounds rejection, and keep edge and highlight geometry independent of source evaluation.
