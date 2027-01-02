## ADDED Requirements

### Requirement: Studio preview
Scadence SHALL offer a Studio dialog for the active native model. It SHALL show a low-resolution preview of the visible solids and let the user orbit the camera and select a lighting preset without changing the model or the modeling viewport.

#### Scenario: Iterate on the shot
- **WHEN** a user opens Studio and changes the camera angle or lighting preset
- **THEN** the preview updates to the latest settings without blocking the modeling UI
- **AND** an older preview result cannot replace the newer shot

### Requirement: Printed-plastic finish
Studio SHALL offer a printed-plastic finish with build-axis layer lines, a user-selectable color, and a material transparency control. The finish applies to all visible bodies in this version. At intermediate transparency, the layer effect SHALL remain visible where lighting and scale reveal it; transparency applies to the material, not the image background.

#### Scenario: Tint a translucent print
- **WHEN** the user chooses a filament color and sets intermediate transparency
- **THEN** the preview and final render show the tinted print with both the layer effect and visible transmission through the part

### Requirement: Render and deliver the image
Studio SHALL render a 1920 × 1080 PNG using the current scene settings and present the completed image in a popup. The popup SHALL allow copying the image to the system clipboard as image data and saving the PNG to a user-selected file.

#### Scenario: Keep a finished shot
- **WHEN** the user renders the current Studio settings
- **THEN** the popup shows the final render with Copy Image and Save PNG actions
- **AND** copying places image data on the clipboard, while saving writes the completed PNG without overwriting an existing file without confirmation

#### Scenario: Render cannot complete
- **WHEN** the model, renderer or device cannot complete the requested render
- **THEN** Studio reports the error and does not present an older image as the new result
