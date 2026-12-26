# Architecture

Scadence uses OpenRSCAD as an in-process SCAD engine. The app coordinates
editing and presentation; the engine evaluates SCAD and provides a triangle
mesh without an external process or intermediate STL.

## Data flow

```text
Rune shell
  ├─ workspace model
  ├─ SCAD editor ── tree-sitter / LSP
  └─ render coordinator
       └─ OpenRSCAD worker thread
            ├─ diagnostics ── editor
            └─ mesh ── GPU viewport
```

## Boundaries

- `app` owns UI composition, commands and platform integration.
- `editor` owns editable buffers and revision tracking, not rendering.
- `language` owns language-level data independent of a particular UI.
- `openscad` owns the OpenRSCAD adapter, file resolver, and diagnostics.
- `viewport` owns renderer-neutral mesh data; the Rune compositor uploads it.
- `workspace` owns project and file lifecycle without depending on Rune.

The non-UI crates deliberately avoid a Rune dependency so they remain easy to
test and could later support a CLI or web host.

## Render scheduling

Opening a file schedules a render immediately; edits schedule one after a
300 ms pause. Only one job runs at a time, and it always uses a text snapshot.
Opened files use their source directory to resolve dependencies even when the
buffer is unsaved; untitled buffers have no filesystem base. Results are accepted
only for the tab, document generation, and text revision that requested them.
Tabs retain their text, caret, scroll offsets, camera, and last preview when
inactive. Switching back shows the cached mesh while a refresh runs. Failures
leave that tab's last valid mesh marked stale. **File → Re-render** refreshes
the active tab on demand.

Changing a tool dimension updates the input immediately. Draft geometry jobs
start at most once every 80 ms and use the newest pending value, rather than
queuing the intermediate values from a drag. The last completed tool preview
stays visible until its replacement arrives. An older mesh can be shown, but
only a preview for the current tool revision can be committed.

