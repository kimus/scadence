## 1. Workspace and camera

- [ ] 1.1 Add Modeling/plane-picker/Sketching state, the Sketch and Solids toolbar entries, the Box creation action, and explicit Exit Sketching. Reuse an existing sketch only when explicitly selected.
- [ ] 1.2 Confirm XY in oblique views, enter directly from an exact XY-facing view, and face the selected XY or offset-XY sketch orthographically. Keep the view on exit and do not write source for entry, plane choice, or empty exit.

## 2. Drawing and presentation

- [ ] 2.1 Move Line into Sketching, add L/R shortcuts with focus guards, and implement Center Rectangle with live width and height, exact entry, and click/Return commit. Retain the armed tool after commit; Escape cancels a draft before exiting.
- [ ] 2.2 Create the sketch and first drawing in one undoable edit; append later drawings to the same sketch via the existing source-editing path. Preserve existing syntax and insert declarations before `view(...)`.
- [ ] 2.3 Add the white active-tool button, dim Center label, white crosshair, and top-center placement hints. Separate orange drafts and blue unfilled editing geometry from filled Modeling regions. Gate snap dots to the active editing sketch and support the green local-origin snap before the first declaration.

## 3. Verification

- [ ] 3.1 Add a native scripted flow for plane confirmation, exact centered rectangles, repeated Line placement, Escape and Undo, editing an offset sketch, and selecting and extruding the finished region with Code closed. Verify that empty entry/exit does not change source or camera on exit.
- [ ] 3.2 Update affected viewport scripts and user documentation. Run `just check`, the new workspace check, and the sketch snap, sketch face, and viewport-action regressions.
