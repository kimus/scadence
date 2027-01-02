## Context

`main.rs` currently places `files::tree` in a separate Project column, while the modeling Items and History drawers live over the viewport. `studio.rs` owns a modal session, a coalescing worker, and the final-image popup. `studio_backend.rs` applies one finish after `solidcraft::studio_scene` captures visible native bodies. The model `view` parser and its targeted edit helpers currently handle item names and Modeling visibility only.

## Goals / Non-Goals

**Goals:** An in-place Studio viewport with independent navigation; one Items/Project panel; per-solid material editing and scene lighting; readable, undoable shot data in the native source; preview/final parity at user-selected output sizes.

**Non-Goals:** A separate CAD workspace or scene file, a materials or HDR asset library, individual light editing, user-named presets, per-face finishes, arbitrary image aspect ratios, or changes to geometry export and CAD visibility semantics.

## Decisions

1. **One viewport, two modes.** Put the destination-labeled Studio/Modeling button in the viewport toolbar. Studio reuses the Rune GPU mesh compositor with its own orbit input, per-solid colors, approximate lighting, and no modeling tools or sketches. Reuse Rune’s panel and control patterns, not the reference app’s styling. Keep final image delivery in the existing modal; Studio settings and render progress remain inline. On a new document open, Modeling is the active mode. The Modeling camera is untouched by Studio navigation.
2. **One Items-style panel with tabs.** Reuse the Items panel frame and its show/hide affordance. Mount either item content or the existing project file tree, not both. Start on Items; do not make directory or document changes select Project by themselves. Keep Project available even with no native model open, including the project-empty screen and text files. Present file errors independently of the active tab so hiding Project does not hide an error.
3. **Presentation data in `.scadence`.** Extend `view.items.<id>` with an optional `material` object. Add one optional `view.studio` object for the camera, lighting, shot-visibility overrides, and resolution. A `hiddenItems` list and corresponding explicit `shownItems` overrides allow visibility to inherit Modeling by default and then diverge in either direction. Keep the two sets disjoint. Material choices use stable body IDs, with a default when no override exists; resetting a finish removes the override. Preserve neighboring fields and comments during localized source edits. Commit a drag or orbit as one undoable edit, and use transient settings during the gesture. Use the normal document save flow, not a sidecar or writes on every drag tick. UI mode, selected body, active inspector tab, and panel open/closed state are not part of the shot.
4. **Capture candidates once, style the shot separately.** Capture finished native solid bodies, including finished bodies hidden in Modeling, without STL. Do not recover consumed or historical bodies. Apply shot visibility, material selection and the stage at render time; derive subject bounds from bodies actually visible in the shot before appending the stage. Preserve body IDs and share native meshes across presentation-only changes. Keep the renderer's explicit transmission and build-axis print effect for Printed Plastic. Smooth presets do not receive the print bump: carry a per-body render-only setting through the Studio renderer (including its scene cache key), not geometry or modelling material state. Keep matte/glossy/translucent material defaults small and support color, roughness and material transparency overrides. Rotate the light rig independently of the saved camera, keeping emissive panels out of the picture.
5. **Interactive composition, separate final render.** Reuse the committed viewport meshes for immediate camera and material feedback, with the same visible-body framing and perspective as the shot. Use simplified surface shading for navigation; print layers and transmission resolve in the final. Final rendering captures the selected shot and output size on **Render**, and stale completions are discarded. Use the existing renderer's admission and cancellation mechanisms, including for 4K. On failure or cancellation, do not show a previous image as the new result, silently lower the size, or switch renderers. The completed frame owns its PNG bytes for exact saving and its decoded pixels for image clipboard output.

Illustrative native source (omitted settings use defaults):

```js
view({
    items: { lattice: { material: { preset: "printed-plastic", color: "#8D665A" } } },
    studio: {
        hiddenItems: ["plinth"],
        camera: { yaw: -0.73, pitch: 0.34 },
        lighting: { preset: "dark", brightness: 1.6, color: "#272A2F", rotation: 0 },
        resolution: "1080p"
    }
});
```

## Risks / Trade-offs

- **Missing or replaced bodies** → Use identity, never name/index/position matching. Remove known deleted/replaced assignments when the app performs that edit; ignore unresolved IDs from manual source edits rather than assigning them to another body. A manual edit keeping the exact ID is an explicit continuation of that identity.
- **Document polling could mistake a view-only source edit for a new geometry job** → Separate cache/revision inputs and test a material, light, and visibility edit without native replay or loss of the current selection.
- **4K increases GPU work and memory** → Keep preview quality unchanged, allow cancellation while work is in flight, and test requested-size output or actionable admission failure. Do not weaken optical validation to make a material or preset render.
- **Layout changes can uncover existing tab and Project behavior** → Exercise native models, text files, a project opened with no active file, and a narrow desktop window in the shared panel. Keep file-open errors visible even when the Project tab is inactive.

## Migration Plan

Existing `view()` files without Studio fields open unchanged; first use defaults to the current warm Printed Plastic and Dark setup, 1080p, and inherited Modeling visibility. Only user edits introduce persisted fields. Older binaries that reject unknown `view()` properties cannot edit files containing the new fields; removing the Studio fields and material overrides restores the previous document form without modifying CAD geometry. Sync the completed `studio-print-render` baseline before syncing or archiving this change. Do not rewrite or archive the baseline as part of this proposal.

## Open Questions

None blocking. Exact layout metrics and visual preset artwork can be chosen during implementation using the existing Rune kit.
