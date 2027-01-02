## 1. Prove the material and scene handoff

- [x] 1.1 Feed a native Scadence fixture with rounded geometry and multiple visible bodies to the SolidCraft render scene without an STL round trip. Verify smooth shading, body separation, and hidden-body exclusion.
- [x] 1.2 Implement and verify the build-axis layer effect, tint, and transmission together. Render the same curved fixture opaque and partly transparent and compare close crops. Do not start the UI work with a material that drops one of the effects.

## 2. Add the Studio dialog

- [x] 2.1 Open Studio from the active native document with orbit, lighting presets, filament color, and a material transparency control. Keep the shot state separate from document editing.
- [x] 2.2 Schedule a low-resolution preview from the current shot state. Coalesce changes, discard stale results, and surface render/device errors without blocking the UI.
- [x] 2.3 Render the same shot at 1920 × 1080 and present the final image in a popup with image clipboard and PNG save actions.

## 3. Verify and document

- [x] 3.1 Cover preview/final settings parity, stale completion and errors with tests. Verify the image is copied as image data and the saved PNG matches the delivered frame. Check overwrite handling.
- [x] 3.2 Run a desktop smoke test on a rounded, multipart model, including intermediate transparency, and document Studio entry and renderer requirements.
