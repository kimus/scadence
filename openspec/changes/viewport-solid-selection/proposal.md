## Why

Whole bodies can be selected in Items and highlighted in the viewport, but clicking the viewport cannot select a solid face or a body. Make geometry directly selectable while keeping selection separate from modeling actions. Visible feature edges will also make selected and unselected shapes easier to read.

## What Changes

- Draw depth-tested visible feature edges on selected and unselected model bodies, without exposing render triangulation as a wireframe.
- Hover outlines the frontmost eligible planar face in cyan. Click selects a face; double-click selects its whole body. Selection alone never edits geometry.
- Shift-click toggles a face. Shift-double-click adds a whole body without clearing other faces or bodies. The same selection can contain both, and Items reflects whole-body selection.
- Start with box faces and other unambiguous planar patches supported by the current preview data. Keep stable face references in Code, arbitrary curved-surface selection, and direct face editing out of scope.

## Capabilities

### New Capabilities

- `viewport-solid-selection`: Visible body edges, direct planar face and body picking, and mixed viewport and Items selection for visual-model documents.

### Modified Capabilities

None published. Existing sketch selection and modeling workflows remain supported.

## Impact

Touches the native viewport renderer and hit testing, per-tab selection state, Items, and action rail eligibility. `.scadence` and `.scad` source formats, saved item metadata, and the renderer dependency are unchanged. Existing body actions keep their explicit input roles rather than guessing from a mixed selection.
