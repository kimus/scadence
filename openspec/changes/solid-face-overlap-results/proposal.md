## Why

Pushing or pulling a supported face should first resize its solid. The current always-visible Add to Body / New Body controls mix that resize with how the result interacts with other solids. Result choices should appear only when the resized body actually overlaps another body.

## What Changes

- Treat signed face movement as a resize in place, preserving the selected item's identity. No overlap means no result group and no Boolean operation, regardless of push or pull.
- When the resized candidate overlaps exactly one other visible body by positive volume, show **New Body | Union | Intersect | Subtract** as a compact button group. Default to **Union** on a newly detected overlap. Contact without shared volume does not count.
- **New Body** keeps the changed solid separate; **Union** combines both bodies; **Intersect** keeps their common volume; **Subtract** removes the neighbor's volume from the resized body and leaves the neighbor unchanged.
- Preview the selected result and commit the resize and any Boolean as one undoable edit with source-backed operands. If several neighbors overlap, let the user keep the resize separate without guessing which neighbor to combine with.

## Capabilities

### New Capabilities

- `solid-face-overlap-results`: Overlap detection and contextual Boolean outputs for solid face push/pull drafts, including source-backed Union.

### Modified Capabilities

None. This extends the completed but unsynced `solid-face-extrude` change. Existing saved face extrusions, including `result: { mode: "new" }`, keep their meaning.

## Impact

Touches solid-face draft previews, OpenRSCAD overlap evaluation, the compact result control, and model operations that represent the saved result. Does not change sketch-region Extrude, curved-face editing, support for arbitrary faces, or the separate World Sketch Planes proposal.
