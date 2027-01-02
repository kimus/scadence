## Context

The planter prototype used SolidCraft's path tracer and an opaque imported normal/color/roughness texture. Scadence uses SolidCraft for geometry, but its normal modeling viewport is a separate shader. The pinned SolidCraft release rejects imported surface maps on nonopaque bodies; a retry with a plain opacity value also failed in the GPU path without explicit transmission. Do not equate the Studio transparency slider with PNG alpha.

## Goals / Non-Goals

**Goals:** Render a native model directly, preview the shot quickly, reproduce the shot at 1080p, and deliver an image from the desktop app. Printed layer lines must survive intermediate transparency.

**Non-Goals:** A second modeling workspace, arbitrary scene editing, per-body assignment, persistent setups, 4K options, and support for every backend or source format in the first version.

## Decisions

- Hand the visible native model snapshot to SolidCraft without flattening it through STL. Reuse the native evaluation route where possible; preserve normals and keep bodies separate. Show an actionable error for geometry or devices the chosen renderer cannot handle.
- Use one shot state for preview and final render. Change only resolution and sampling quality between them. Render off the UI thread, coalesce rapid preview updates, and discard stale results.
- Use one build-axis layer spacing and material roughness default. First validate a render-only layer normal effect together with explicit transmissive optics on a curved part. Prefer a renderer-side procedural normal effect if the pinned renderer cannot combine render-mesh normals with transmission. Do not silently drop either effect or add steps to editable CAD geometry.
- Start with a neutral and a dark studio preset and orbit controls. The completed popup owns the PNG bytes for both save and clipboard; neither action rerenders.

## Risks / Trade-offs

- Material support is the first gate, not a UI polish task. Compare opaque and intermediate-transparency crops and confirm the layer lines and visibility through the part in both quality levels before building the full dialog. If this requires a SolidCraft renderer change, keep it isolated from viewport and model editing.
- Fine layers can alias in a low-resolution preview. Filter the effect rather than exaggerating it in the final shot; the preview primarily serves framing and lighting.
- Rendering can be slow or unavailable on some devices. Report failures and keep the modeling app responsive rather than falling back to a visually different final render.
