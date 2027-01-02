## Why

The product renders made with SolidCraft are one-offs. Users need to frame, light, and render their own Scadence models without rebuilding the model or assembling a scene by hand.

## What Changes

- Add a Studio dialog for the active `.scadence` model with a low-resolution preview, camera orbit, and a small set of lighting presets.
- Provide a printed-plastic material with layer lines, a color picker, and a material transparency control. Start with one finish for the whole model.
- Render a 1080p PNG using the preview's camera, lighting, and finish. Show the result in a popup with Copy Image and Save PNG actions.
- Leave model files and the modeling viewport unchanged. Exclude custom scene editing, per-part materials, 4K controls, and saved Studio setups from this change.

## Capabilities

### New Capabilities

- `studio-print-render`: Preview and render the active model as a product image with a configurable printed finish.

### Modified Capabilities

None.

## Impact

Touches the desktop UI, the SolidCraft scene and render-job integration, and native image clipboard and save handling. SolidCraft's current planar texture route rejects transparent bodies, so the printed finish needs a rendering path that supports layers and transparency together.
