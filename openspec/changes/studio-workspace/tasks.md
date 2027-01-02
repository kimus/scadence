## 1. Native shot state

- [x] 1.1 Extend the native `view()` parser and targeted edit helpers for `items.<id>.material` and the `studio` object. Test defaulting, invalid values, comments, and preserving adjacent Modeling metadata during edits.
- [x] 1.2 Wire normal Save and Undo for Studio source edits, coalescing a continuous gesture into one undo step. Keep assignments attached to IDs on rename, remove overrides on known deletes or replacements, and verify orphaned IDs never retarget.
- [x] 1.3 Separate geometry revisions from presentation revisions and capture finished SolidCraft bodies by ID, including Modeling-hidden candidates but excluding consumed/history/draft bodies. Test show/hide overrides, visible-shot framing, and that appearance edits reuse captured geometry and do not change Modeling exports.

## 2. Desktop workspace and inspectors

- [x] 2.1 Replace the standalone Project column with the shared collapsible Items-style panel. Add **Items | Project** tabs, default to Items, keep file errors outside tab visibility, and cover project navigation with no active model and with a text tab.
- [x] 2.2 Move live Studio into the viewport. Add the destination-labeled Studio/Modeling switch in the viewport toolbar, preserve both cameras, keep modeling actions out of Studio, and show finished solids with eye toggles and material swatches in Studio Items.
- [x] 2.3 Add the toggleable right **Materials | Lighting** inspector. Implement per-solid finish selection, editable settings and reset; add Dark/Neutral/Bright light-box presets, tint, brightness and direction. Verify changing a light does not move the camera or change filament colors.
- [x] 2.4 Show each body's color in the real-time preview and apply its full finish, including per-body print layers, in the final render. Verify a multipart fixture with tinted translucent Printed Plastic beside a smooth opaque body and check that switching presets invalidates any material-dependent renderer cache.

## 3. Render and verify

- [x] 3.1 Add the **Resolution** dropdown (720p, 1080p, 1440p, 4K) and separate **Render** button. Keep the real-time viewport independent of output resolution; add inline progress and cancellation, and ensure failures or stale jobs never publish a result or silently downsize.
- [x] 3.2 Drive the existing result popup from the completed frame and actual dimensions. Verify settings parity, output dimensions, cancellation/failure behavior, image clipboard, exact PNG delivery, and overwrite confirmation.
- [x] 3.3 Run a live desktop smoke on a rounded multipart model: use both panel tabs and modes, give distinct materials to separate solids, save and reopen the same Studio shot, and render at two selected sizes including a high-resolution run or explicit admission refusal. Update the desktop and native-file documentation and run formatting, Clippy, and diff checks.
