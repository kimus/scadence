## Why

The XY Sketch workspace makes Line and Center Rectangle available without opening Code, but its shortcuts look like label text and pointer placement lacks grid and direction controls. Users should be able to draw on the grid they see and temporarily constrain a drawing without typing dimensions.

## What Changes

- Show small, dim keycap badges beside drawing tools and Exit Sketching. Keep Rectangle’s Center subtitle and the white active-tool icon button.
- Snap pointer placement to the visible minor sketch grid by default. Change the step with zoom, show its current value, and provide a toggle independent of geometry snapping.
- Hold Shift to lock a Line horizontally or vertically in sketch coordinates, or to make a Center Rectangle square. Release Shift to resume unconstrained placement. Preserve exact typed dimensions and existing geometry links.

## Capabilities

### New Capabilities

- `sketch-placement-controls`: Keyboard badges, adaptive grid snapping, and temporary Shift constraints in the Sketch workspace.

### Modified Capabilities

None. This builds on the `sketch-workspace` change, which has not been synced to the published specs.

## Impact

Touches the Sketch toolbar, viewport sketch grid, and Line and Center Rectangle placement. No change to source syntax or ordinary `.scad` files. Additional Rectangle modes, Snap to Guides, and persistent constraints are out of scope.
