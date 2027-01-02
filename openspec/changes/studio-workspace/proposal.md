## Why

Studio currently puts framing and lighting in a modal preview, gives every solid the same finish, and loses the shot when it closes. Make it a workspace for composing repeatable product photos without changing how the model is built or exported.

## What Changes

- Switch between Modeling and Studio from the viewport toolbar. Studio uses a real-time shaded view for framing and orbiting; only the completed image opens in a popup.
- Turn Items and Project into tabs in the same collapsible Items-style panel. Show Items by default and never show both panel contents at once. Studio Items lists only finished solids and can hide or show them for the shot.
- Put Materials and Lighting in a toggleable right inspector. Assign a finish per solid, choose from a small visual palette, or inherit the default. Adjust the light-box tint, brightness, and direction and choose a built-in light preset.
- Store material assignments under `view.items` and save Studio visibility, camera, lighting, and output resolution under `view.studio`. Reopen in Modeling with the shot ready to use. Treat these edits like other undoable document edits, without changing geometry or geometry exports.
- Put a separate **Resolution** dropdown (720p, 1080p, 1440p, 4K) beside **Render**. Keep the real-time viewport independent of output resolution. Show progress and cancellation in Studio and keep Copy Image and Save PNG in the final popup.
- Leave named user presets, custom light rigs, and per-face materials out of this change.

## Capabilities

### New Capabilities

- `desktop-item-panel`: Shared, mutually exclusive Items and Project tabs in the desktop Items-style panel.

### Modified Capabilities

- `studio-print-render`: Replace the modal live preview with an in-viewport workspace, add per-solid materials and saved shot settings, and allow multiple output resolutions. The baseline delta is in the completed `studio-print-render` change; sync that baseline before syncing or archiving this follow-up.

## Impact

Touches the Rune window layout and Items/History drawers, native project file browser, `.scadence` `view()` parser and source edits, SolidCraft scene capture, and Studio render scheduling and delivery. Existing files without Studio settings retain compatible defaults. Modeling visibility, CAD history, and geometry export contracts do not change.
