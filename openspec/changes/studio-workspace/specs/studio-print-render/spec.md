## MODIFIED Requirements

### Requirement: Studio preview
Scadence SHALL offer Modeling and Studio modes for the active native model, switched from the viewport toolbar by a control labeled for the destination mode. Studio SHALL use a real-time shaded viewport for navigation and SHALL provide orbit controls and a toggleable right inspector with Materials and Lighting tabs. Studio SHALL keep its own camera and SHALL NOT move the Modeling camera or edit model geometry. A camera gesture SHALL update the viewport without starting or waiting for a final render.

#### Scenario: Iterate on the shot
- **WHEN** a user switches to Studio and changes the camera angle or lighting preset
- **THEN** the viewport shows the latest Studio preview without blocking the UI
- **AND** only an explicit Render request starts path tracing

#### Scenario: Zoom the Studio shot
- **WHEN** the user scrolls the mouse wheel over the Studio viewport
- **THEN** the Studio camera zooms in or out without moving the Modeling camera
- **AND** the shot saves the zoom and uses it for the final render

#### Scenario: Pan the Studio shot
- **WHEN** the user drags with the right or middle mouse button in Studio
- **THEN** the shot pans without orbiting, selecting a solid, or moving the Modeling camera
- **AND** the shot saves the pan and uses it for the final render

#### Scenario: Fit the Studio shot
- **WHEN** the user chooses **Fit Shot** from the Studio viewport toolbar
- **THEN** Studio resets pan and zoom to frame the visible solids without changing the camera angle, lighting, or materials

#### Scenario: Select a solid in the viewport
- **WHEN** the user clicks a visible solid without orbiting
- **THEN** Studio highlights the frontmost solid under the pointer and selects it for material editing
- **AND** the Modeling selection is unchanged

#### Scenario: Switch back to Modeling
- **WHEN** the user switches back using the destination control in the viewport toolbar
- **THEN** the Modeling viewport and its previous camera return
- **AND** toggling modes does not start a final render or discard the Studio shot

### Requirement: Printed-plastic finish
Studio SHALL apply materials by finished solid, with a default for solids without an override. The Materials inspector SHALL show the selected solid and its current finish, and offer a small visual palette containing Printed Plastic, Matte, Glossy, and Translucent. Users SHALL be able to adjust color, roughness, and material transparency for the selected solid and reset it to the default. The real-time preview SHALL show per-solid colors. In the final render, Printed Plastic SHALL retain build-axis layers, including at intermediate transparency where lighting and scale reveal them, with visible transmission through the part. Material transparency SHALL NOT make the image background transparent.

#### Scenario: Tint a translucent print without changing its neighbor
- **WHEN** the user chooses Printed Plastic for one solid, sets a filament color and intermediate transparency, and assigns Matte to another solid
- **THEN** the real-time preview shows both solid colors
- **AND** the final shows the tinted print with both the layer effect and visible transmission beside the matte solid

#### Scenario: Inherit and restore a default finish
- **WHEN** the user resets a solid's custom material
- **THEN** the override is removed and the default finish applies in preview and final

### Requirement: Render and deliver the image
Studio SHALL provide a **Resolution** dropdown separate from a button labeled **Render**. The resolution presets SHALL be 720p (1280 × 720), 1080p (1920 × 1080, the default), 1440p (2560 × 1440), and 4K (3840 × 2160). The choice SHALL affect only the final image. Studio SHALL render the requested size using the shot's preview camera, lighting, visibility, and materials, show progress and a cancel action in the workspace, and open a popup only for the completed image. The popup SHALL show the delivered dimensions and offer Copy Image and Save PNG without rerendering.

#### Scenario: Keep a finished shot
- **WHEN** the user selects 1440p and presses Render
- **THEN** the real-time viewport remains independent of the output size and the final popup contains the 2560 × 1440 shot
- **AND** copying places image data on the clipboard, while saving writes the completed PNG without overwriting an existing file without confirmation

#### Scenario: Render cannot complete
- **WHEN** the model, renderer, or device cannot complete the requested render, including when 4K exceeds available limits
- **THEN** Studio reports the error in the workspace
- **AND** it does not lower the requested size, switch renderers, or present an older image as the new result

#### Scenario: Cancel a render
- **WHEN** the user cancels final rendering before completion
- **THEN** Studio remains available without publishing a result popup from that request

## ADDED Requirements

### Requirement: Studio visibility for finished solids
The Items tab in Studio SHALL list finished solid bodies only, excluding sketches, consumed or historical bodies, and transient tool previews. Studio SHALL provide eye toggles and material swatches for those solids. Shot visibility SHALL inherit Modeling visibility unless the user overrides it for Studio, and toggling a solid in Studio SHALL NOT change Modeling visibility or geometry exports.

#### Scenario: Hide a finished solid only in the shot
- **WHEN** the user hides a visible finished solid in Studio
- **THEN** both Studio preview and final omit that solid
- **AND** Modeling and geometry exports retain their previous visibility

#### Scenario: Reveal a finished solid hidden in Modeling
- **WHEN** the user shows a finished solid that was hidden in Modeling
- **THEN** it enters the Studio shot without revealing it in Modeling
- **AND** consumed bodies and sketches are not offered as candidates

### Requirement: Studio light box
The Lighting inspector SHALL offer Dark, Neutral, and Bright presets and editable light-box color, brightness, and direction. Lighting changes SHALL apply to the shot independently of filament colors and camera pose.

#### Scenario: Move a highlight without orbiting
- **WHEN** the user rotates the light direction and changes the light-box tint
- **THEN** the viewport approximates the lighting changes and the final resolves the selected light box
- **AND** the camera and selected solid's material remain unchanged

### Requirement: Persist the Studio shot in view metadata
Scadence SHALL store per-solid material overrides in `view.items` keyed by body identity and Studio visibility overrides, camera, lighting, and output resolution in `view.studio`. Studio edits SHALL participate in normal source Save and Undo, with a continuous gesture recorded as one undoable edit. Native documents without Studio fields SHALL remain readable and use defaults. Reopening a saved document SHALL start in Modeling and make its saved shot available in Studio. An unresolved assignment SHALL NOT be transferred to a different body automatically.

#### Scenario: Reopen the same shot
- **WHEN** the user saves a model with per-solid finishes, a hidden Studio item, a moved camera, colored lighting, and a 720p final resolution
- **THEN** reopening starts in Modeling and switching to Studio restores those choices
- **AND** the model still exports according to its Modeling visibility

#### Scenario: Undo a material drag or rename a body
- **WHEN** the user changes a solid's material through a continuous drag
- **THEN** one Undo returns that finish to its previous value
- **WHEN** the user renames that same solid without changing its identity
- **THEN** its material still follows it

#### Scenario: A saved solid is no longer available
- **WHEN** a solid referenced by a saved material or visibility override is deleted or replaced with a different identity
- **THEN** Studio does not apply its override to another solid
