# Changelog

## 0.3.0

### Modeling

- Chamfer or fillet planar outer rims and slot openings. Pick whole edges, preview signed drags, and select the finished faces to edit the treatment.
- Move planar faces and resize slot walls or ends while carrying supported chamfers and fillets along. **Extrude Face** remains a separate operation.
- Trim or extend straight sketch lines at real boundaries. Each click is one undo step.
- Turn on **Snap to Guides** to pick up temporary alignments and intersections by hovering while sketching.
- Dense previews finish sooner: Scadence reuses intermediate meshes and skips triangles that cannot affect surface picking.

### Files and exports

- **File → Export…** and `scadence export` convert native models to STL, 3MF, or standalone OpenSCAD, and convert OpenSCAD geometry to a portable `.scadence` mesh. Imported meshes do not reconstruct editable history.
- Geometry export uses the active buffer and Customize settings in the desktop app. The CLI uses the saved source and refuses to overwrite an existing file.
- On macOS, **File → Export Build Movie…** and `scadence animate` replay authored native history and write H.264 MP4 using AVFoundation, without FFmpeg.
- Pass a `.scadence` path to the desktop executable to open the model directly.
