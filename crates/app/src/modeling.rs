use std::collections::{BTreeMap, BTreeSet};

use rune::tok::{self, type_};
use rune::{El, Phase, PointerPress, ScrollSpec, Shape, TextEdit, Tx, canvas, col, row, text};
use rune_kit_core::{Button, IconButton, Kit, MenuItem, TextInput, context_menu, root};
use scadence_openscad::model;

use crate::{State, files, preview::Projection, tabs::Tab};

pub mod edge_treatment;
pub mod extrude;
pub(crate) mod linear_pattern;
pub use linear_pattern::confirm as confirm_linear_pattern;
pub mod parameters;
pub mod placement;
pub mod sketch_faces;
pub mod snapping;
pub mod solid_selection;
pub mod workspace;

#[derive(Default)]
pub struct ModelUi {
    workspace: workspace::Workspace,
    solids_open: bool,
    pub snap_disabled: bool,
    grid_snap_disabled: bool,
    guides_on: bool,
    pub hidden_bodies: BTreeSet<String>,
    box_bodies: BTreeSet<String>,
    pub filleted_bodies: BTreeSet<String>,
    pub finished_cap_bodies: BTreeSet<String>,
    edge_treatment: Option<edge_treatment::Draft>,
    hidden_sketches: BTreeSet<String>,
    visibility_revision: Option<crate::document::Revision>,
    pub history: bool,
    pub parameters: parameters::Parameters,
    pub items_closed: bool,
    collapsed_groups: BTreeSet<ItemKind>,
    open_history: Option<String>,
    split_open: bool,
    solid_open: Option<model::SolidOperation>,
    pattern: Option<linear_pattern::Draft>,
    keep_removed: bool,
    extrude: Option<extrude::Draft>,
    extrude_face_hint: Option<String>,
    draft_version: u64,
    placement: Option<placement::Placement>,
    pub viewport_moved: bool,
    pick: Option<sketch_faces::Pick>,
    inspected_extrude: Option<String>,
    selection: solid_selection::Selection,
    before_solid_press: Option<solid_selection::Selection>,
    hovered_face: Option<(String, usize)>,
    hovered_edge: Option<(String, solid_selection::Edge)>,
    hovered_region: Option<(String, usize)>,
    menu: Option<(String, PointerPress)>,
    fields: BTreeMap<Field, FieldEdit>,
    error: Option<String>,
}

impl ModelUi {
    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.contains_item(id)
    }
}

fn append(tab: &mut Tab, source: &str) {
    let edit = &mut tab.document.edit;
    let Ok(model) = model::read(&edit.text) else {
        return;
    };
    let (range, before, after) = model.declaration_site(&edit.text);
    edit.set_selection(range.start, range.end);
    edit.insert_user(&format!("{before}{source}{after}"));
}

pub fn items_width(viewport_width: f32) -> f32 {
    (viewport_width * 0.42).clamp(125.0, 213.0)
}

pub fn left_overlay(tab: &Tab, kit: &Kit, viewport_width: f32) -> El {
    let id = tab.id;
    let toggle = IconButton::from_el_with(|ink| {
        let mut shape = Shape::new();
        for (y, right) in [(3.0, 15.0), (7.0, 12.0), (11.0, 12.0), (15.0, 15.0)] {
            shape = shape.stroke(vec![[3.0, y], [right, y]], 1.5, ink);
        }
        canvas(shape).size(18.0, 18.0).inert()
    })
    .label("Items")
    .expanded(!tab.model_ui.items_closed)
    .side(34.0)
    .on_press(move |state: &mut State| {
        if let Some(tab) = state.tabs.get_mut(id) {
            tab.model_ui.items_closed = !tab.model_ui.items_closed;
        }
    })
    .build(kit)
    .key("model-items-toggle");
    let mut rail = row()
        .key("model-left-overlay")
        .pin(Some(8.0), Some(8.0), None, Some(8.0))
        .items_start()
        .gap(6.0);
    if !tab.model_ui.items_closed {
        rail = rail.child(drawer(
            kit,
            "model-items",
            "Items",
            items_width(viewport_width),
            close_button(
                kit,
                "model-items-close",
                "Close Items",
                move |state: &mut State| {
                    if let Some(tab) = state.tabs.get_mut(id) {
                        tab.model_ui.items_closed = true;
                    }
                },
            ),
            items(tab, kit),
        ));
    }
    let toolbar = col()
        .w(42.0)
        .gap(4.0)
        .padding(4.0)
        .radius(9.0)
        .fill(kit.c.layer_01)
        .border(1.0, tok::theme(true).card_border)
        .child(toggle)
        .child(code_button(tab, kit));
    rail.child(
        col()
            .gap(8.0)
            .child(kit.elevate(toolbar, &kit.elevation.floating))
            .child(tools(tab, kit)),
    )
}

fn code_button(tab: &Tab, kit: &Kit) -> El {
    let id = tab.id;
    let label = if tab.show_model_code {
        "Hide Code"
    } else {
        "Show Code"
    };
    IconButton::from_el_with(|ink| {
        let shape = Shape::new()
            .stroke(vec![[6.0, 5.0], [2.5, 9.0], [6.0, 13.0]], 1.5, ink)
            .stroke(vec![[12.0, 5.0], [15.5, 9.0], [12.0, 13.0]], 1.5, ink)
            .stroke(vec![[10.5, 4.0], [7.5, 14.0]], 1.3, ink);
        canvas(shape).size(18.0, 18.0).inert()
    })
    .label(label)
    .help(label)
    .expanded(tab.show_model_code)
    .side(34.0)
    .on_press(move |state: &mut State| {
        if let Some(tab) = state.tabs.get_mut(id) {
            tab.show_model_code = !tab.show_model_code;
        }
    })
    .build(kit)
    .key("model-code")
}

fn visibility_button(tab: &Tab, item: &model::Item, key: &str, kit: &Kit) -> El {
    let id = tab.id;
    let item_id = item.id.clone();
    let hidden = item.hidden;
    let label = format!("{} {}", if hidden { "Show" } else { "Hide" }, item.name);
    IconButton::from_el_with(move |ink| {
        let pupil = (0..=16)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 16.0;
                [9.0 + a.cos() * 2.4, 9.0 + a.sin() * 2.4]
            })
            .collect::<Vec<_>>();
        let shape = Shape::new()
            .stroke(
                vec![
                    [1.5, 9.0],
                    [4.5, 5.7],
                    [9.0, 4.5],
                    [13.5, 5.7],
                    [16.5, 9.0],
                    [13.5, 12.3],
                    [9.0, 13.5],
                    [4.5, 12.3],
                    [1.5, 9.0],
                ],
                1.25,
                ink,
            )
            .stroke(pupil, 1.2, ink);
        let shape = if hidden {
            shape.stroke(vec![[3.0, 3.0], [15.0, 15.0]], 1.7, ink)
        } else {
            shape
        };
        canvas(shape).size(18.0, 18.0).inert()
    })
    .label(label.clone())
    .help(label)
    .variant(rune_kit_core::IconButtonVariant::GhostMuted)
    .side(22.0)
    .on_press(move |state: &mut State, tx: &mut Tx| toggle_visibility(state, id, &item_id, tx))
    .build(kit)
    .key(format!("model-item-eye-{key}"))
}

fn displayed_model(tab: &Tab) -> Result<model::Model, String> {
    let source = &tab.document.edit.text;
    match tab.replay_boundary {
        Some(end) => model::read_through(source, end),
        None => model::read(source),
    }
}

pub(crate) fn clear_replay_tools(tab: &mut Tab) {
    tab.model_ui.workspace = Default::default();
    tab.model_ui.extrude = None;
    tab.model_ui.pattern = None;
    tab.model_ui.edge_treatment = None;
}

pub(super) fn sync_replay_visibility(tab: &mut Tab) {
    tab.model_ui.visibility_revision = None;
    sync_visibility(tab);
}

pub fn sync_visibility(tab: &mut Tab) -> bool {
    let revision = tab.document.revision();
    if tab.model_ui.visibility_revision == Some(revision) {
        return false;
    }
    tab.model_ui.visibility_revision = Some(revision);
    let Ok(model) = displayed_model(tab) else {
        return false;
    };
    let sketches = model
        .sketches
        .iter()
        .filter(|sketch| sketch.item.hidden)
        .map(|s| s.item.id.clone())
        .collect();
    tab.model_ui.box_bodies = model
        .bodies()
        .filter(|f| f.has_box_faces())
        .map(|f| f.body.id.clone())
        .collect();
    tab.model_ui.filleted_bodies = model
        .bodies()
        .filter(|feature| {
            matches!(
                feature.geometry,
                model::Geometry::EdgeTreatment {
                    kind: model::EdgeTreatment::Fillet,
                    ..
                }
            )
        })
        .map(|feature| feature.body.id.clone())
        .collect();
    tab.model_ui.finished_cap_bodies = model
        .bodies()
        .filter(|f| f.uses_finished_cap(&model))
        .map(|f| f.body.id.clone())
        .collect();
    let bodies = model
        .features
        .into_iter()
        .filter(|f| f.body.hidden)
        .map(|f| f.body.id)
        .collect();
    let changed = sketches != tab.model_ui.hidden_sketches || bodies != tab.model_ui.hidden_bodies;
    tab.model_ui.hidden_sketches = sketches;
    tab.model_ui.hidden_bodies = bodies;
    changed
}

fn toggle_visibility(state: &mut State, id: crate::tabs::TabId, item_id: &str, tx: &mut Tx) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    if let Ok(model) = model::read(&tab.document.edit.text)
        && item(&model, item_id).is_some()
    {
        let (range, value) = model.visibility_edit(&tab.document.edit.text, item_id);
        let edit = &mut tab.document.edit;
        edit.set_selection(range.start, range.end);
        edit.insert_user(&value);
        sync_visibility(tab);
    }
    tab.model_ui.menu = None;
    files::sync_title(state, tx);
}

pub fn item_menu(tab: Option<&Tab>, kit: &Kit, viewport: El) -> El {
    let Some(tab) = tab.filter(|tab| tab.document.is_model()) else {
        return viewport;
    };
    let Some((item_id, point)) = &tab.model_ui.menu else {
        return viewport;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return viewport;
    };
    let Some(entry) = item(&model, item_id) else {
        return viewport;
    };
    let id = tab.id;
    let visibility = item_id.clone();
    let rename = item_id.clone();
    let delete = item_id.clone();
    let mut layer = Vec::new();
    let viewport = context_menu("model-item-menu", viewport, Some(*point))
        .item(
            MenuItem::new(if entry.hidden { "Show" } else { "Hide" })
                .key("item-menu-visibility")
                .on_select_tx(move |state: &mut State, tx: &mut Tx| {
                    toggle_visibility(state, id, &visibility, tx)
                }),
        )
        .item(MenuItem::new("Rename").key("item-menu-rename").on_select(
            move |state: &mut State| {
                if let Some(tab) = state.tabs.get_mut(id) {
                    edit_field(tab, Field::Name(rename.clone()));
                    tab.model_ui.menu = None;
                }
            },
        ))
        .item(
            MenuItem::new("Delete")
                .key("item-menu-delete")
                .on_select_tx(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(id) {
                        if let Err(error) = delete_item(tab, &delete) {
                            tab.model_ui.error = Some(error);
                        }
                        tab.model_ui.menu = None;
                        files::sync_title(state, tx);
                    }
                }),
        )
        .on_close(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                tab.model_ui.menu = None;
            }
        })
        .build(kit, &mut layer);
    root(viewport, layer)
}

fn delete_item(tab: &mut Tab, item_id: &str) -> Result<(), String> {
    let edit = &mut tab.document.edit;
    let model = model::read(&edit.text)?;
    let declaration = if let Some(feature) = model.feature(item_id) {
        if matches!(feature.geometry, model::Geometry::Split { .. }) {
            return Err(
                "This body is one of two Split outputs. Edit the Split step in Code to remove it."
                    .into(),
            );
        }
        if let model::Geometry::Boolean { op, .. } = feature.geometry {
            return Err(format!(
                "This body is a {} output. Edit the step in Code to remove it.",
                op.label()
            ));
        }
        if matches!(
            feature.geometry,
            model::Geometry::SolidExtrude {
                mode: model::SolidExtrudeMode::Add,
                ..
            } | model::Geometry::WallMove { .. }
        ) {
            return Err(
                "This body is an Add to Body result. Edit the Extrude step in Code to remove it."
                    .into(),
            );
        }
        if model.is_referenced(&feature.binding) {
            return Err(
                "This body is used by a later step. Remove the dependent step first.".into(),
            );
        }
        feature.declaration.clone()
    } else {
        let sketch = model.sketch(item_id).ok_or("Item no longer exists.")?;
        if let Some(feature) = model.features.iter().find(
            |f| matches!(&f.geometry, model::Geometry::Extrude { sketch, .. } if sketch == item_id),
        ) {
            return Err(format!(
                "This sketch drives {}. Delete dependent bodies first.",
                feature.body.name
            ));
        }
        sketch.declaration.clone()
    };
    let (range, replacement) = model.deletion_edit(&edit.text, declaration, item_id);
    edit.set_selection(range.start, range.end);
    edit.insert_user(&replacement);
    tab.model_ui.fields.clear();
    tab.model_ui.error = None;
    solid_selection::clear(tab);
    if tab.model_ui.open_history.as_deref() == Some(item_id) {
        tab.model_ui.open_history = None;
    }
    sync_visibility(tab);
    Ok(())
}

fn close_button(kit: &Kit, key: &str, label: &str, action: impl Fn(&mut State) + 'static) -> El {
    IconButton::from_el_with(|ink| {
        let cross = Shape::new()
            .stroke(vec![[5.0, 5.0], [13.0, 13.0]], 1.5, ink)
            .stroke(vec![[13.0, 5.0], [5.0, 13.0]], 1.5, ink);
        canvas(cross).size(18.0, 18.0).inert()
    })
    .label(label)
    .help(label)
    .side(26.0)
    .on_press(action)
    .build(kit)
    .key(key)
}

fn active_sketch<'a>(tab: &Tab, model: &'a model::Model) -> Option<&'a model::Sketch> {
    match tab.model_ui.selection.single_item() {
        Some(id) => model.sketch(id),
        None if tab.model_ui.selection.is_empty() => {
            model.sketches.first().filter(|_| model.sketches.len() == 1)
        }
        None => None,
    }
}

pub fn cancel_tools(tab: &mut Tab) -> bool {
    let pattern = tab.model_ui.pattern.take().is_some();
    let pick = sketch_faces::cancel(tab);
    let place = tab.model_ui.placement.take().is_some();
    let draft = tab.model_ui.extrude.take().is_some();
    tab.model_ui.extrude_face_hint = None;
    let workspace = std::mem::take(&mut tab.model_ui.workspace);
    let solids = std::mem::take(&mut tab.model_ui.solids_open);
    let split = std::mem::take(&mut tab.model_ui.split_open);
    let solid = tab.model_ui.solid_open.take().is_some();
    solid_selection::orbit(tab);
    edge_treatment::cancel(tab)
        || pattern
        || pick
        || place
        || draft
        || !matches!(workspace, workspace::Workspace::Modeling)
        || solids
        || split
        || solid
}

#[derive(Clone, Copy)]
enum Glyph {
    Box,
    Line,
    Trim,
    Extend,
    Slot,
    Pattern,
    Face,
    Extrude,
    Split,
    Subtract,
    Intersect,
    Chamfer,
    Fillet,
    Cancel,
}

struct RailAction {
    label: String,
    button: IconButton,
    disabled: bool,
}

impl RailAction {
    fn on_press<M>(mut self, handler: impl rune::IntoPressHandler<M>) -> Self {
        self.button = self.button.on_press(handler);
        self
    }

    fn expanded(mut self, expanded: bool) -> Self {
        self.button = self.button.expanded(expanded);
        self
    }

    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.button = self.button.disabled(disabled);
        self
    }

    fn build(self, kit: &Kit, key: &str) -> El {
        let ink = if self.disabled {
            tok::theme(true).text_secondary
        } else {
            tok::theme(true).text
        };
        row()
            .key(format!("{key}-row"))
            .items_center()
            .gap(8.0)
            .child(self.button.build(kit).key(key))
            .child(
                text(self.label)
                    .font(type_::BODY)
                    .color(ink)
                    .key(format!("{key}-label"))
                    .inert(),
            )
    }
}

fn action(label: impl Into<String>, glyph: Glyph) -> RailAction {
    let label = label.into();
    let button = IconButton::from_el_with(move |ink| {
        let paths: &[&[[f32; 2]]] = match glyph {
            Glyph::Box => &[
                &[
                    [2., 5.],
                    [8., 2.],
                    [14., 5.],
                    [14., 12.],
                    [8., 15.],
                    [2., 12.],
                    [2., 5.],
                    [8., 8.],
                    [14., 5.],
                ],
                &[[8., 8.], [8., 15.]],
            ],
            Glyph::Line => &[
                &[[3., 13.], [13., 3.]],
                &[[2., 13.], [4., 13.]],
                &[[12., 3.], [14., 3.]],
            ],
            Glyph::Trim => &[
                &[[2., 11.], [8., 11.]],
                &[[11., 11.], [14., 11.]],
                &[[11., 3.], [5., 14.]],
            ],
            Glyph::Extend => &[
                &[[2., 8.], [12., 8.]],
                &[[9., 5.], [12., 8.], [9., 11.]],
                &[[14., 3.], [14., 13.]],
            ],
            Glyph::Slot => &[&[
                [4., 5.],
                [12., 5.],
                [14., 6.],
                [15., 8.],
                [14., 10.],
                [12., 11.],
                [4., 11.],
                [2., 10.],
                [1., 8.],
                [2., 6.],
                [4., 5.],
            ]],
            Glyph::Pattern => &[
                &[[2., 2.], [6., 2.], [6., 6.], [2., 6.], [2., 2.]],
                &[[10., 2.], [14., 2.], [14., 6.], [10., 6.], [10., 2.]],
                &[[2., 10.], [6., 10.], [6., 14.], [2., 14.], [2., 10.]],
                &[[10., 10.], [14., 10.], [14., 14.], [10., 14.], [10., 10.]],
            ],
            Glyph::Face => &[&[[2., 6.], [11., 3.], [14., 10.], [5., 13.], [2., 6.]]],
            Glyph::Extrude => &[
                &[[2., 10.], [8., 7.], [14., 10.], [8., 13.], [2., 10.]],
                &[[8., 8.], [8., 2.]],
                &[[5., 5.], [8., 2.], [11., 5.]],
            ],
            Glyph::Split => &[
                &[[2., 4.], [14., 4.], [14., 12.], [2., 12.], [2., 4.]],
                &[[8., 2.], [8., 14.]],
            ],
            Glyph::Subtract | Glyph::Intersect => &[
                &[[2., 5.], [10., 5.], [10., 13.], [2., 13.], [2., 5.]],
                &[[5., 2.], [13., 2.], [13., 10.], [5., 10.], [5., 2.]],
                if matches!(glyph, Glyph::Subtract) {
                    &[[4., 8.], [11., 8.]]
                } else {
                    &[[6., 7.], [8., 9.], [10., 7.]]
                },
            ],
            Glyph::Chamfer => &[&[
                [2., 2.],
                [2., 14.],
                [14., 14.],
                [14., 7.],
                [9., 2.],
                [2., 2.],
            ]],
            Glyph::Fillet => &[&[
                [2., 2.],
                [2., 14.],
                [14., 14.],
                [14., 8.],
                [13.5, 5.7],
                [12.2, 3.8],
                [10.3, 2.5],
                [8., 2.],
                [2., 2.],
            ]],
            Glyph::Cancel => &[&[[4., 4.], [12., 12.]], &[[12., 4.], [4., 12.]]],
        };
        let shape = paths.iter().fold(Shape::new(), |shape, path| {
            shape.stroke(path.to_vec(), 1.2, ink)
        });
        canvas(shape).size(16., 16.).inert()
    })
    .label(&label)
    .side(34.0);
    RailAction {
        label,
        button,
        disabled: false,
    }
}

pub fn selection_badge(tab: &Tab, kit: &Kit) -> Option<El> {
    let summary = solid_selection::summary(tab)?;
    Some(
        row()
            .key("selection-badge")
            .pin(Some(0.), None, Some(0.), Some(12.))
            .center()
            .inert()
            .child(
                row()
                    .padding(6.)
                    .px(10.)
                    .radius(6.)
                    .fill(kit.c.layer_01)
                    .child(
                        text(summary)
                            .font(type_::BODY)
                            .color(tok::theme(true).text)
                            .key("model-solid-selection"),
                    ),
            ),
    )
}

fn tool_panel_position([x, y]: [f32; 2], [width, height]: [f32; 2], [w, h]: [f32; 2]) -> [f32; 2] {
    let left = if x + 19. + w <= width {
        x + 19.
    } else {
        x - 19. - w
    };
    [
        left.clamp(0., (width - w).max(0.)),
        (y - 20.).clamp(0., (height - h).max(0.)),
    ]
}

fn replay_click_tools(dock: El, kit: &Kit, click: &crate::movie_presentation::Click) -> El {
    use crate::movie_presentation::Tool;
    let button = |label: &str, glyph, key, selected| {
        let mut item = action(label, glyph);
        if selected && click.down() {
            item.button = item
                .button
                .variant(rune_kit_core::IconButtonVariant::Contrast)
                .pressed(true);
        }
        item.build(kit, key)
            .children(selected.then(|| click.marker()))
    };
    let dock = dock
        .child(button(
            "Sketch",
            Glyph::Face,
            "model-sketch",
            click.tool == Tool::Sketch,
        ))
        .child(button(
            "Solids",
            Glyph::Box,
            "model-solids",
            click.tool == Tool::Solids,
        ));
    let (label, glyph, key) = match click.tool {
        Tool::Box => ("Box", Glyph::Box, "model-box"),
        Tool::Extrude => ("Extrude", Glyph::Extrude, "model-extrude"),
        Tool::Pattern => ("Linear Pattern", Glyph::Pattern, "model-linear-pattern"),
        Tool::Split => ("Split", Glyph::Split, "model-split"),
        Tool::MoveFace => ("Move Face", Glyph::Extrude, "model-move-face"),
        Tool::Subtract => ("Subtract", Glyph::Subtract, "model-subtract"),
        Tool::Intersect => ("Intersect", Glyph::Intersect, "model-intersect"),
        Tool::Cutter => (
            click.label.as_deref().unwrap_or("Cutter"),
            Glyph::Box,
            "movie-cutter",
        ),
        Tool::Chamfer => ("Chamfer", Glyph::Chamfer, "model-chamfer"),
        Tool::Fillet => ("Fillet", Glyph::Fillet, "model-fillet"),
        _ => return dock,
    };
    dock.children((click.tool == Tool::Cutter).then(|| {
        text("Choose a solid cutter")
            .font(type_::BODY)
            .color(kit.c.text_muted)
    }))
    .child(button(label, glyph, key, true))
}

fn tools(tab: &Tab, kit: &Kit) -> El {
    let id = tab.id;
    let rail = || {
        col()
            .gap(4.0)
            .pl(4.0)
            .items_start()
            .key("model-action-rail")
    };
    let mut dock = rail();
    if let Some(click) = tab
        .movie_visual
        .click
        .as_ref()
        .filter(|click| click.tool.sketch_key().is_none())
    {
        return replay_click_tools(dock, kit, click);
    }
    if workspace::active(tab) {
        return dock.child(workspace::controls(tab, kit));
    }
    if placement::active(tab) {
        return dock.child(placement::controls(tab, kit).key("model-placement-controls"));
    }
    if extrude::current(tab).is_some() {
        return dock;
    }
    if let Some(draft) = &tab.model_ui.pattern {
        return dock.child(linear_pattern::controls(tab, kit, draft));
    }
    if let Some(draft) = edge_treatment::current(tab) {
        return dock.children(
            edge_treatment::floating_axis(tab)
                .is_none()
                .then(|| edge_treatment::controls(tab, kit, draft)),
        );
    }
    dock = dock.child(
        action("Sketch", Glyph::Face)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if let Some(tab) = s.tabs.get_mut(id) {
                    workspace::enter(tab, tx);
                }
            })
            .build(kit, "model-sketch"),
    );
    let solids_open = tab.model_ui.solids_open;
    dock = dock.child(
        action("Solids", Glyph::Box)
            .expanded(solids_open)
            .on_press(move |s: &mut State| {
                if let Some(tab) = s.tabs.get_mut(id) {
                    tab.model_ui.solids_open = !solids_open;
                }
            })
            .build(kit, "model-solids"),
    );
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return dock;
    };
    if solid_selection::idle(tab)
        && let Some((_, kind, _)) = edge_treatment::editable(tab, &model)
    {
        let glyph = if kind == model::EdgeTreatment::Fillet {
            Glyph::Fillet
        } else {
            Glyph::Chamfer
        };
        dock = dock.child(
            action(
                format!(
                    "Edit {}{}",
                    if solid_selection::selected_treatment_face(tab).is_some() {
                        ""
                    } else {
                        "Latest "
                    },
                    kind.label()
                ),
                glyph,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if let Some(tab) = s.tabs.get_mut(id) {
                    edge_treatment::edit_selected(tab, tx);
                }
            })
            .build(kit, "model-edit-edge-treatment"),
        );
    }
    let rim = solid_selection::idle(tab)
        .then(|| solid_selection::rim_pick(tab, &model))
        .flatten();
    if let Some(rim) = rim.as_ref().filter(|rim| !rim.complete) {
        let (label, key) = if rim.slot.is_some() {
            ("Select Slot Rim", "model-select-slot-rim")
        } else if rim.planar.is_some_and(|rim| rim.inner) {
            ("Select Inner Rim", "model-select-inner-rim")
        } else {
            ("Select Outer Rim", "model-select-outer-rim")
        };
        dock = dock.child(
            action(label, Glyph::Face)
                .on_press(move |state: &mut State| {
                    if let Some(tab) = state.tabs.get_mut(id) {
                        solid_selection::complete_rim(tab);
                    }
                })
                .build(kit, key),
        );
    }
    if let Some(slot) = rim
        .as_ref()
        .and_then(|rim| rim.slot)
        .filter(|s| s.half > 0.)
        && tab
            .preview
            .slot_rims
            .values()
            .any(|slots| slots.len() > 1 && slots.iter().any(|s| s.reference == slot.reference))
    {
        dock = dock.child(
            action("Select All Slot Rims", Glyph::Face)
                .on_press(move |s: &mut State| {
                    if let Some(tab) = s.tabs.get_mut(id)
                        && let Ok(model) = model::read(&tab.document.edit.text)
                    {
                        solid_selection::all_slot_rims(tab, &model);
                    }
                })
                .build(kit, "model-select-all-slot-rims"),
        );
    }
    let edge_tools = solid_selection::box_edges(tab).is_some()
        || rim.is_some_and(|rim| rim.can_treat())
        || solid_selection::opening_batch(tab).is_some();
    let straight_seam = solid_selection::selected_straight_seams(tab).is_some();
    if solid_selection::idle(tab) && (edge_tools || straight_seam) {
        for (kind, glyph, key) in [
            (
                model::EdgeTreatment::Chamfer,
                Glyph::Chamfer,
                "model-chamfer",
            ),
            (model::EdgeTreatment::Fillet, Glyph::Fillet, "model-fillet"),
        ] {
            dock = dock.child(
                action(kind.label(), glyph)
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            edge_treatment::start(tab, kind, tx);
                        }
                    })
                    .build(kit, key),
            );
        }
    }
    let sketch = active_sketch(tab, &model);
    if sketch_faces::is_picking(tab) {
        return dock
            .children(sketch_faces::controls(tab, kit).map(|el| el.key("model-picking-controls")));
    }
    if let Some(sketch) = sketch
        && sketch.drawings.len() == 1
        && sketch.single_profile().is_some()
    {
        let name = sketch.item.id.clone();
        dock = dock.child(
            action("Extrude", Glyph::Extrude)
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && let Err(error) = extrude::start(tab, &name, None, tx)
                    {
                        tab.model_ui.error = Some(error);
                    }
                })
                .build(kit, "model-extrude"),
        );
    }
    if solid_selection::can_extrude_regions(tab) {
        dock = dock.child(
            action("Extrude", Glyph::Extrude)
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && let Err(error) = solid_selection::extrude_regions(tab, tx)
                    {
                        tab.model_ui.error = Some(error);
                    }
                })
                .build(kit, "model-extrude"),
        );
    }
    let mut resize_available = solid_selection::moveable_solid_faces(tab, &model, None).is_some();
    if resize_available {
        dock = dock.child(
            action("Move Face", Glyph::Extrude)
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && let Err(error) = extrude::start_move(tab, tx)
                    {
                        tab.model_ui.extrude_face_hint = Some(error);
                    }
                })
                .build(kit, "model-move-face"),
        );
    } else if solid_selection::one_face_selected(tab) {
        for (axis, label) in ["X", "Y", "Z"].into_iter().enumerate() {
            if solid_selection::moveable_solid_faces(tab, &model, Some(axis)).is_some() {
                resize_available = true;
                dock = dock.child(
                    action(format!("Move Face · {label}"), Glyph::Extrude)
                        .on_press(move |state: &mut State, tx: &mut Tx| {
                            if let Some(tab) = state.tabs.get_mut(id)
                                && let Err(error) = extrude::start_move_on_axis(tab, Some(axis), tx)
                            {
                                tab.model_ui.extrude_face_hint = Some(error);
                            }
                        })
                        .build(kit, &format!("model-move-face-{label}")),
                );
            }
        }
    }
    use crate::solid_mesh::TreatmentPick;
    let hint = match solid_selection::selected_treatment(tab) {
        Some(TreatmentPick::Ambiguous) => {
            Some("This face has no unique treatment. Choose a step in History.")
        }
        Some(TreatmentPick::Step(_)) if !resize_available => {
            Some("This finish is editable, but its resize target is unavailable.")
        }
        _ => None,
    };
    if let Some(hint) = hint {
        dock = dock.child(
            text(hint)
                .font(type_::LABEL)
                .color(kit.c.text_muted)
                .max_w(190.)
                .wrap()
                .key("model-treatment-pick-hint"),
        );
    }
    if solid_selection::face_selection(tab).is_some() {
        dock = dock.child(
            action("Extrude Face", Glyph::Extrude)
                .on_press(move |state: &mut State, tx: &mut Tx| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && let Err(error) = extrude::start_solid(tab, tx)
                    {
                        tab.model_ui.extrude_face_hint = Some(error);
                    }
                })
                .build(kit, "model-extrude"),
        );
    }
    if solids_open {
        let plane = tab
            .model_ui
            .selection
            .sketch_target()
            .and_then(|id| model.sketch(id))
            .map(|s| s.item.id.clone());
        dock = dock.child(
            action("Box", Glyph::Box)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        placement::start(tab, plane.clone(), tx);
                    }
                })
                .build(kit, "model-box"),
        );
    }
    if let Some(target) = tab
        .model_ui
        .selection
        .single_item()
        .and_then(|id| model.feature(id))
    {
        if !target.body.hidden && tab.preview.solids.contains_key(&target.body.id) {
            let seed = target.binding.clone();
            dock = dock.child(
                action("Linear Pattern", Glyph::Pattern)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if let Some(tab) = s.tabs.get_mut(id) {
                            linear_pattern::start(tab, &seed, tx);
                        }
                    })
                    .build(kit, "model-linear-pattern"),
            );
        }
        dock = dock.child(split_tools(tab, &model, target, kit));
        if model.bodies().any(|body| body.binding != target.binding) {
            if let Some(op) = tab.model_ui.solid_open {
                return rail().children(solid_tools(tab, &model, target, kit, op));
            }
            for op in model::SolidOperation::ALL {
                dock = dock.children(solid_tools(tab, &model, target, kit, op));
            }
        }
    }
    dock
}

fn split_tools(tab: &Tab, model: &model::Model, target: &model::Feature, kit: &Kit) -> El {
    let id = tab.id;
    let mut group = col().key("model-split-tools").gap(4.0).child(
        action("Split", Glyph::Split)
            .expanded(tab.model_ui.split_open)
            .on_press(move |state: &mut State| {
                if let Some(tab) = state.tabs.get_mut(id) {
                    tab.model_ui.split_open = !tab.model_ui.split_open;
                    tab.model_ui.solid_open = None;
                }
            })
            .build(kit, "model-split"),
    );
    if tab.model_ui.split_open {
        group = group.child(
            action("World XY Plane", Glyph::Face)
                .on_press(move |s: &mut State, tx: &mut Tx| add_split(s, id, None, tx))
                .build(kit, "model-split-world"),
        );
        for fixture in model
            .bodies()
            .filter(|f| f.binding != target.binding && f.has_box_faces())
        {
            let cutter = fixture.binding.clone();
            group = group.child(
                action(format!("{} · Top", fixture.body.name), Glyph::Face)
                    .on_press(move |s: &mut State, tx: &mut Tx| add_split(s, id, Some(&cutter), tx))
                    .build(kit, &format!("model-split-face-{}", fixture.binding)),
            );
        }
    }
    group
}

fn add_split(state: &mut State, id: crate::tabs::TabId, cutter: Option<&str>, tx: &mut Tx) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some(target) = tab
        .model_ui
        .selection
        .single_item()
        .and_then(|id| model.feature(id))
    else {
        return;
    };
    let plane = if let Some(cutter) = cutter {
        format!("{cutter}.face(\"top\")")
    } else {
        let Some((_, mesh)) = tab
            .preview
            .bodies
            .iter()
            .find(|(id, _)| id == &target.body.id)
        else {
            tab.model_ui.error =
                Some("Wait for the selected body to render before splitting it.".into());
            return;
        };
        let z = crate::preview::bounds(mesh).center[2];
        format!("plane({{ point: [0, 0, {z}], normal: [0, 0, 1] }})")
    };
    let [negative, positive] = model.next_output_bindings(["negative", "positive"]);
    append(
        tab,
        &format!(
            "\nconst {{ negative: {negative}, positive: {positive} }} = split({}, {plane}, {{ keepTargetId: true }});\n",
            target.binding
        ),
    );
    tab.model_ui.split_open = false;
    tab.model_ui.history = true;
    files::sync_title(state, tx);
}

fn solid_tools(
    tab: &Tab,
    model: &model::Model,
    target: &model::Feature,
    kit: &Kit,
    op: model::SolidOperation,
) -> Vec<El> {
    let id = tab.id;
    let call = op.call();
    let open = tab.model_ui.solid_open == Some(op);
    let mut actions = vec![
        action(
            op.label(),
            if op == model::SolidOperation::Subtract {
                Glyph::Subtract
            } else {
                Glyph::Intersect
            },
        )
        .expanded(open)
        .on_press(move |s: &mut State| {
            if let Some(tab) = s.tabs.get_mut(id) {
                tab.model_ui.solid_open = (!open).then_some(op);
                tab.model_ui.split_open = false;
            }
        })
        .build(kit, &format!("model-{call}")),
    ];
    if open {
        let theme = tok::theme(true);
        let keep = tab.model_ui.keep_removed;
        actions.push(
            action(
                if keep {
                    "Keep Removed: On"
                } else {
                    "Keep Removed: Off"
                },
                Glyph::Split,
            )
            .expanded(keep)
            .on_press(move |s: &mut State| {
                if let Some(tab) = s.tabs.get_mut(id) {
                    tab.model_ui.keep_removed = !tab.model_ui.keep_removed;
                }
            })
            .build(kit, &format!("model-{call}-keep")),
        );
        actions.push(
            text("Choose a solid cutter")
                .key("model-cutter-hint")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
        for cutter in model.bodies().filter(|body| body.binding != target.binding) {
            let binding = cutter.binding.clone();
            actions.push(
                action(cutter.body.name.clone(), Glyph::Box)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        add_boolean(s, id, op, &binding, tx)
                    })
                    .build(kit, &format!("model-{call}-cutter-{}", cutter.binding)),
            );
        }
    }
    actions
}

fn add_boolean(
    state: &mut State,
    id: crate::tabs::TabId,
    op: model::SolidOperation,
    cutter: &str,
    tx: &mut Tx,
) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some(target) = tab
        .model_ui
        .selection
        .single_item()
        .and_then(|id| model.feature(id))
    else {
        return;
    };
    if target.binding == cutter
        || !model
            .by_binding(cutter)
            .is_some_and(|body| model.is_current(body))
    {
        return;
    }
    let [result, removed] = model.next_output_bindings(["result", "removed"]);
    let call = op.call();
    let source = if tab.model_ui.keep_removed {
        format!(
            "\nconst {{ result: {result}, removed: {removed} }} = {call}({}, {cutter}, {{ keepRemoved: true }});\n",
            target.binding
        )
    } else {
        format!("\nconst {result} = {call}({}, {cutter});\n", target.binding)
    };
    append(tab, &source);
    tab.model_ui.solid_open = None;
    tab.model_ui.history = true;
    files::sync_title(state, tx);
}

pub fn outlines(tab: &Tab, [w, h]: [f32; 2]) -> El {
    let projection = Projection::current(tab, [w, h]);
    let project = |point: [f32; 3]| projection.screen(point.map(f64::from));
    let ink = sketch_faces::INK;
    let mut shape = Shape::new();
    for outline in &tab.preview.outline {
        if (tab.movie_visual.focus || tab.model_ui.hidden_sketches.contains(&outline.id))
            && tab.movie_visual.reveal.as_ref() != Some(&outline.id)
            && workspace::id(tab) != Some(outline.id.as_str())
        {
            continue;
        }
        let selected = !workspace::editing(tab)
            && tab.model_ui.is_selected(&outline.id)
            && !sketch_faces::is_picking(tab);
        let color = if selected {
            sketch_faces::HIGHLIGHT_INK
        } else {
            ink
        };
        for (closed, line) in outline
            .contours
            .iter()
            .map(|line| (true, line))
            .chain(outline.open_lines.iter().map(|line| (false, line)))
        {
            shape = shape.stroke(
                line.iter()
                    .copied()
                    .chain(line.first().copied().filter(|_| closed))
                    .map(project)
                    .collect::<Vec<_>>(),
                if selected { 2.4 } else { 1.5 },
                color,
            );
        }
    }
    if tab.replay_boundary.is_none() {
        shape = workspace::paint(tab, shape, projection, [w, h]);
    }
    for path in &tab.movie_visual.strokes {
        shape = shape.stroke(
            path.iter().copied().map(project).collect::<Vec<_>>(),
            2.2,
            ink,
        );
    }
    for path in &tab.movie_visual.highlights {
        shape = shape.stroke(
            path.iter().copied().map(project).collect::<Vec<_>>(),
            3.,
            sketch_faces::HIGHLIGHT_INK,
        );
    }
    for &point in &tab.movie_visual.dots {
        let [x, y] = project(point);
        let ring = |radius: f32| {
            (0..12)
                .map(|i| {
                    let angle = std::f32::consts::TAU * i as f32 / 12.;
                    [x + radius * angle.cos(), y + radius * angle.sin()]
                })
                .collect::<Vec<_>>()
        };
        shape = shape
            .fill(ring(5.), rune::Color::srgb(0x171b22))
            .fill(ring(3.4), sketch_faces::HIGHLIGHT_INK);
    }
    shape = sketch_faces::paint(tab, shape, project);
    shape = placement::paint(tab, shape, projection);
    shape = extrude::paint(tab, shape, projection);
    canvas(shape)
        .size(w, h)
        .pin(Some(0.0), Some(0.0), None, None)
        .inert()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ItemKind {
    Sketch,
    Body,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Name(String),
    Drawing(String, usize, usize),
    Distance(String),
    BoxCoordinate(String, usize),
    PatternAxis(String, usize, bool),
    PlaneCoordinate(String, usize),
}

struct FieldEdit {
    original: String,
    text: TextEdit,
}

impl Field {
    fn span(&self, model: &model::Model) -> Option<std::ops::Range<usize>> {
        match self {
            Self::Name(_) => None,
            Self::Drawing(id, drawing, index) => match model.sketch(id)?.drawings.get(*drawing)? {
                model::Drawing::Rectangle { fields, radius, .. } => {
                    fields.get(*index).cloned().or_else(|| radius.clone())
                }
                model::Drawing::Slot { fields } => fields.get(*index).cloned(),
                model::Drawing::Line { .. }
                | model::Drawing::Circle { .. }
                | model::Drawing::Arc { .. } => None,
            },
            Self::Distance(id) => match &model.by_binding(id)?.geometry {
                model::Geometry::Extrude { distance, .. }
                | model::Geometry::SolidExtrude { distance, .. }
                | model::Geometry::WallMove { distance, .. }
                | model::Geometry::MoveFace { distance, .. } => Some(distance.clone()),
                model::Geometry::EdgeTreatment { amount, .. }
                | model::Geometry::SeamTreatment { amount, .. }
                | model::Geometry::RimTreatment { amount, .. } => Some(amount.clone()),
                _ => None,
            },
            Self::PatternAxis(id, axis, distance) => match &model.by_binding(id)?.geometry {
                model::Geometry::Pattern { axes, .. } => {
                    let axis = axes[*axis].as_ref()?;
                    Some(
                        if *distance {
                            &axis.distance
                        } else {
                            &axis.count
                        }
                        .clone(),
                    )
                }
                _ => None,
            },
            Self::BoxCoordinate(id, index) => match &model.by_binding(id)?.geometry {
                model::Geometry::Box { at, .. } if *index < 3 => Some(at.as_ref()?[*index].clone()),
                model::Geometry::Box { size, .. } => Some(size[*index - 3].clone()),
                model::Geometry::Cylinder { at, .. } if *index < 3 => Some(at[*index].clone()),
                model::Geometry::Cylinder { radius, .. } if *index == 3 => Some(radius.clone()),
                model::Geometry::Cylinder { height, .. } => Some(height.clone()),
                _ => None,
            },
            Self::PlaneCoordinate(id, index) => match &model.by_binding(id)?.geometry {
                model::Geometry::Split {
                    plane: model::SplitPlane::World { point, .. },
                    ..
                } if *index < 3 => Some(point[*index].clone()),
                model::Geometry::Split {
                    plane: model::SplitPlane::World { normal, .. },
                    ..
                } => Some(normal[*index - 3].clone()),
                _ => None,
            },
        }
    }

    fn named_item<'a>(&self, model: &'a model::Model) -> Option<&'a model::Item> {
        match self {
            Self::Name(id) => item(model, id),
            _ => None,
        }
    }

    fn suffix(&self) -> &str {
        match self {
            Self::Distance(id)
            | Self::BoxCoordinate(id, _)
            | Self::PlaneCoordinate(id, _)
            | Self::PatternAxis(id, ..)
                if id != "body_1" =>
            {
                id
            }
            _ => "",
        }
    }
}

fn item<'a>(model: &'a model::Model, id: &str) -> Option<&'a model::Item> {
    model
        .sketch(id)
        .map(|s| &s.item)
        .or_else(|| model.feature(id).map(|feature| &feature.body))
}

fn edit_field(tab: &mut Tab, field: Field) {
    let source = &tab.document.edit.text;
    if let Ok(model) = model::read(source)
        && let Some(value) = field
            .named_item(&model)
            .map(|item| item.name.as_str())
            .or_else(|| field.span(&model).map(|span| &source[span]))
    {
        if matches!(field, Field::Name(_)) {
            tab.model_ui
                .fields
                .retain(|field, _| !matches!(field, Field::Name(_)));
            tab.model_ui.error = None;
        }
        tab.model_ui.fields.insert(
            field,
            FieldEdit {
                text: TextEdit::new(value),
                original: value.to_owned(),
            },
        );
    }
}

fn apply_field(state: &mut State, id: crate::tabs::TabId, field: &Field, tx: &mut Tx) {
    let Some(tab) = state.tabs.get_mut(id) else {
        return;
    };
    let Some(draft) = tab.model_ui.fields.get(field) else {
        return;
    };
    let result = (|| {
        let source = &tab.document.edit.text;
        let model = model::read(source)?;
        let value = &draft.text.text;
        if let Field::Name(item_id) = field {
            let item = item(&model, item_id).ok_or("Item no longer exists.")?;
            if item.name != draft.original {
                return Err("The display name changed. Reopen Rename and try again.".into());
            }
            if value == &item.name {
                return Ok((0..0, String::new()));
            }
            return model.name_edit(source, item_id, value);
        }
        let range = field.span(&model).ok_or("Field is no longer editable.")?;
        if source[range.clone()] != draft.original {
            return Err(
                "The source changed this property. Edit the new value and try again.".into(),
            );
        }
        model::expression_edit(range, value)
    })();
    match result {
        Ok((range, replacement)) => {
            if tab.document.edit.text[range.clone()] != replacement {
                let edit = &mut tab.document.edit;
                edit.set_selection(range.start, range.end);
                edit.insert_user(&replacement);
            }
            tab.model_ui.fields.remove(field);
            tab.model_ui.error = None;
            files::sync_title(state, tx);
        }
        Err(error) => {
            tab.model_ui.fields.remove(field);
            tab.model_ui.error = Some(error);
        }
    }
}

fn field_editor(tab: &Tab, kit: &Kit, field: Field, draft: &FieldEdit) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let submit_field = field.clone();
    let press_field = field.clone();
    let edit_key = field.clone();
    let input = TextInput::new(&draft.text)
        .label("Model field")
        .on_edit_opt(move |state: &mut State| {
            Some(
                &mut state
                    .tabs
                    .get_mut(id)?
                    .model_ui
                    .fields
                    .get_mut(&edit_key)?
                    .text,
            )
        })
        .on_submit(move |s: &mut State, tx: &mut Tx| apply_field(s, id, &submit_field, tx))
        .build(kit)
        .key("model-field-input")
        .w_full();
    let mut group = col().w_full().gap(4.0).child(input).child(
        row()
            .gap(4.0)
            .child(
                Button::new("Apply")
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        apply_field(s, id, &press_field, tx)
                    })
                    .build(kit)
                    .key("model-field-apply"),
            )
            .child(
                Button::new("Cancel")
                    .on_press(move |state: &mut State| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            tab.model_ui.fields.remove(&field);
                            tab.model_ui.error = None;
                        }
                    })
                    .build(kit),
            ),
    );
    if let Some(error) = &tab.model_ui.error {
        group = group.child(text(error.clone()).font(type_::BODY).color(theme.text));
    }
    group
}

fn item_glyph(kind: ItemKind, ink: rune::Color) -> El {
    let shape = match kind {
        ItemKind::Body => Shape::new()
            .stroke(
                vec![
                    [3.0, 5.0],
                    [8.0, 2.0],
                    [13.0, 5.0],
                    [13.0, 11.0],
                    [8.0, 14.0],
                    [3.0, 11.0],
                    [3.0, 5.0],
                    [8.0, 8.0],
                    [13.0, 5.0],
                ],
                1.0,
                ink,
            )
            .stroke(vec![[8.0, 8.0], [8.0, 14.0]], 1.0, ink),
        ItemKind::Sketch => {
            let joints = [[3.5, 8.0], [11.7, 3.5], [11.7, 12.5]];
            let mut shape = Shape::new().stroke(joints.to_vec(), 1.0, ink).stroke(
                vec![joints[0], joints[2]],
                1.0,
                ink,
            );
            for [x, y] in joints {
                shape = shape.stroke(
                    vec![
                        [x - 1.6, y],
                        [x, y - 1.6],
                        [x + 1.6, y],
                        [x, y + 1.6],
                        [x - 1.6, y],
                    ],
                    1.0,
                    ink,
                );
            }
            shape
        }
    };
    canvas(shape).size(16.0, 16.0).inert()
}

fn group_glyph(open: bool, ink: rune::Color) -> El {
    let arrow = if open {
        vec![[2.0, 6.0], [5.0, 9.0], [8.0, 6.0]]
    } else {
        vec![[3.5, 4.5], [6.5, 7.5], [3.5, 10.5]]
    };
    let folder = vec![
        [15.0, 3.0],
        [21.0, 3.0],
        [23.0, 5.0],
        [29.0, 5.0],
        [30.0, 6.0],
        [30.0, 12.0],
        [29.0, 13.0],
        [15.0, 13.0],
        [14.0, 12.0],
        [14.0, 4.0],
    ];
    canvas(Shape::new().stroke(arrow, 1.25, ink).fill(folder, ink))
        .size(32.0, 16.0)
        .inert()
}

fn items(tab: &Tab, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let parsed = displayed_model(tab);
    let mut list = col().w_full().gap(1.0);
    for (kind, title, key) in [
        (ItemKind::Body, "Bodies", "body"),
        (ItemKind::Sketch, "Sketches", "sketch"),
    ] {
        let open = !tab.model_ui.collapsed_groups.contains(&kind);
        list = list.child(
            row()
                .w_full()
                .h(24.0)
                .px(4.0)
                .gap(4.0)
                .items_center()
                .radius(5.0)
                .key(format!("model-items-group-{key}"))
                .role("button")
                .label(title)
                .expanded(open)
                .focusable(true)
                .hover_fill(theme.control_off)
                .child(group_glyph(open, kit.c.icon_muted))
                .child(text(title).font(type_::BODY).color(theme.text_secondary))
                .on_press(move |state: &mut State| {
                    if let Some(tab) = state.tabs.get_mut(id)
                        && !tab.model_ui.collapsed_groups.remove(&kind)
                    {
                        tab.model_ui.collapsed_groups.insert(kind);
                    }
                }),
        );
        if !open {
            continue;
        }
        let Some(model) = parsed.as_ref().ok() else {
            continue;
        };
        match kind {
            ItemKind::Sketch => {
                for (i, sketch) in model.sketches.iter().enumerate() {
                    let key = if i == 0 { "sketch" } else { &sketch.item.id };
                    list = list.child(item_row(tab, kit, kind, &sketch.item, key));
                }
            }
            ItemKind::Body => {
                for feature in model.bodies() {
                    let key = if feature.body.id == "body_1" {
                        "body"
                    } else {
                        &feature.body.id
                    };
                    list = list.child(item_row(tab, kit, kind, &feature.body, key));
                }
            }
        }
    }
    if let Some(error) = &tab.model_ui.error {
        list = list.child(
            text(error.clone())
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    list
}

fn item_row(tab: &Tab, kit: &Kit, kind: ItemKind, item: &model::Item, key: &str) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let select_id = item.id.clone();
    let menu_id = item.id.clone();
    // A selected subelement highlights its owner without replacing the subelement selection.
    let selected = tab.model_ui.is_selected(&item.id)
        || match kind {
            ItemKind::Body => {
                solid_selection::faces(tab, &item.id).next().is_some()
                    || solid_selection::has_edges(tab, &item.id)
            }
            ItemKind::Sketch => {
                workspace::id(tab) == Some(item.id.as_str())
                    || tab.model_ui.selection.has_region_in(&item.id)
            }
        };
    let hidden = item.hidden;
    let select = row()
        .h_full()
        .items_center()
        .grow(1.0)
        .min_w(0.0)
        .gap(7.0)
        .key(format!("model-item-{key}"))
        .role("button")
        .label(&item.name)
        .focusable(true)
        .opacity(if item.hidden { 0.55 } else { 1.0 })
        .child(item_glyph(kind, kit.c.icon_muted))
        .child(
            text(&item.name)
                .font(type_::BODY)
                .color(theme.text)
                .min_w(0.0)
                .truncate_fade(),
        )
        .on_press(move |state: &mut State, tx: &mut Tx| {
            if let Some(tab) = state.tabs.get_mut(id) {
                if kind == ItemKind::Sketch && !hidden {
                    if workspace::id(tab) != Some(select_id.as_str()) {
                        solid_selection::item(tab, &select_id, false, false);
                        workspace::enter(tab, tx);
                    } else {
                        tx.focus("preview-surface", false);
                    }
                } else {
                    solid_selection::item(tab, &select_id, kind == ItemKind::Body, tx.mods().shift);
                }
            }
        });
    let row = row()
        .w_full()
        .h(24.0)
        .items_center()
        .pl(32.0)
        .pr(3.0)
        .gap(4.0)
        .radius(5.0)
        .fill(if selected {
            kit.c.layer_02
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(kit.c.layer_02)
        .hover_group_pointer()
        .child(select)
        .child(
            row()
                .group_opacity(0.0, 1.0)
                .group_focus_within(format!("model-item-eye-{key}"))
                .child(visibility_button(tab, item, key, kit)),
        )
        .on_secondary_press(move |state: &mut State, p: PointerPress, _| {
            if let Some(tab) = state.tabs.get_mut(id) {
                solid_selection::item(tab, &menu_id, kind == ItemKind::Body, false);
                tab.model_ui.menu = Some((menu_id.clone(), p));
            }
        });
    let field = Field::Name(item.id.clone());
    if let Some(draft) = tab.model_ui.fields.get(&field) {
        col()
            .w_full()
            .gap(4.0)
            .child(row)
            .child(field_editor(tab, kit, field, draft))
    } else {
        row
    }
}

pub fn history(tab: &Tab, kit: &Kit) -> El {
    let theme = tok::theme(true);
    let id = tab.id;
    let mut list = col().w_full().gap(7.0);
    if tab.preview.has_history_error() {
        list = list.child(
            Button::new("Retry Preview")
                .on_press(|state: &mut State, tx: &mut Tx| state.render.request(&state.tabs, tx))
                .build(kit)
                .key("history-retry-preview"),
        );
    }
    if let Ok(model) = displayed_model(tab) {
        let mut steps = Vec::new();
        for (i, sketch) in model.sketches.iter().enumerate() {
            let binding = &sketch.item.id;
            let open = tab.model_ui.open_history.as_ref() == Some(binding);
            let key = if i == 0 {
                "history-sketch".into()
            } else {
                format!("history-sketch-{binding}")
            };
            let mut step = col().w_full().gap(4.0).child(step_header(
                id,
                binding,
                &key,
                open,
                &format!("Sketch · {}", sketch.item.name),
                tab.preview.step_issues.contains_key(binding),
                kit,
            ));
            if open {
                for (d, drawing) in sketch.drawings.iter().enumerate() {
                    let (name, labels): (&str, &[&str]) = match drawing {
                        model::Drawing::Rectangle {
                            radius: Some(_), ..
                        } => ("Rectangle", &["X", "Y", "Width", "Depth", "Corner Radius"]),
                        model::Drawing::Rectangle { .. } => {
                            ("Rectangle", &["X", "Y", "Width", "Depth"])
                        }
                        model::Drawing::Line { .. } => ("Line", &[]),
                        model::Drawing::Circle { .. } => ("Circle", &[]),
                        model::Drawing::Arc { .. } => ("Arc", &[]),
                        model::Drawing::Slot { .. } => {
                            ("Slot", &["X", "Y", "Width", "Overall Length", "Angle"])
                        }
                    };
                    if sketch.drawings.len() > 1 {
                        step = step.child(text(name).font(type_::BODY).color(theme.text_secondary));
                    }
                    for (p, label) in labels.iter().enumerate() {
                        step = step.child(property(
                            tab,
                            kit,
                            &model,
                            Field::Drawing(binding.clone(), d, p),
                            label,
                        ));
                    }
                }
            }
            steps.push((sketch.declaration.start, step));
        }
        for feature in &model.features {
            let binding = &feature.binding;
            let open = tab.model_ui.open_history.as_ref() == Some(binding);
            let issue = tab.preview.step_issues.get(binding);
            if let model::Geometry::Split {
                target,
                plane,
                positive,
            } = &feature.geometry
            {
                if *positive {
                    continue;
                }
                let results = model
                    .features
                    .iter()
                    .filter(|f| f.declaration == feature.declaration);
                let name = model
                    .by_binding(target)
                    .map_or(target.as_str(), |f| f.body.name.as_str());
                let warning = issue.is_some()
                    || results.clone().any(|f| {
                        tab.preview
                            .message
                            .contains(&format!("Split [{}]", f.binding))
                    });
                let mut step = col().w_full().gap(4.0).child(step_header(
                    id,
                    binding,
                    &format!("history-split-{binding}"),
                    open,
                    &format!("Split · {name}"),
                    warning,
                    kit,
                ));
                if open {
                    match plane {
                        model::SplitPlane::World { .. } => {
                            step = step.child(
                                text("Cutting plane · World")
                                    .font(type_::BODY)
                                    .color(theme.text_secondary),
                            );
                            for (i, label) in [
                                "Point X", "Point Y", "Point Z", "Normal X", "Normal Y", "Normal Z",
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                step = step.child(property(
                                    tab,
                                    kit,
                                    &model,
                                    Field::PlaneCoordinate(binding.clone(), i),
                                    label,
                                ));
                            }
                        }
                        model::SplitPlane::Face { binding, face } => {
                            let name = model
                                .by_binding(binding)
                                .map_or(binding.as_str(), |f| f.body.name.as_str());
                            step = step.child(
                                text(format!("Cutting face · {name} / {}", face.name()))
                                    .font(type_::BODY)
                                    .color(theme.text_secondary),
                            );
                        }
                    }
                    for result in results {
                        let side = if matches!(
                            result.geometry,
                            model::Geometry::Split { positive: true, .. }
                        ) {
                            "Positive"
                        } else {
                            "Negative"
                        };
                        step = step.child(result_panel(kit, result, side));
                    }
                }
                if let Some(issue) = issue {
                    step = step.child(issue_label(kit, issue));
                }
                steps.push((feature.declaration.start, step));
                continue;
            }

            if let model::Geometry::Boolean {
                op,
                cutter,
                removed,
                ..
            } = &feature.geometry
            {
                if *removed {
                    continue;
                }
                let warning = issue.is_some()
                    || tab
                        .preview
                        .message
                        .contains(&format!("{} [{binding}]", op.label()));
                let mut step = col().w_full().gap(4.0).child(step_header(
                    id,
                    binding,
                    &format!("history-{}-{binding}", op.call()),
                    open,
                    &format!("{} · {}", op.label(), feature.body.name),
                    warning,
                    kit,
                ));
                if open {
                    let cutter_name = model
                        .by_binding(cutter)
                        .map_or(cutter.as_str(), |body| body.body.name.as_str());
                    step = step.child(
                        text(format!("Cutter · {cutter_name}"))
                            .font(type_::BODY)
                            .color(theme.text_secondary),
                    );
                    let removed = model.features.iter().find(|f| {
                        f.declaration == feature.declaration
                            && matches!(f.geometry, model::Geometry::Boolean { removed: true, .. })
                    });
                    let keep = if removed.is_some() { "On" } else { "Off" };
                    step = step
                        .child(
                            text(format!("Keep Removed · {keep}"))
                                .font(type_::BODY)
                                .color(theme.text_secondary),
                        )
                        .child(result_panel(
                            kit,
                            feature,
                            if *op == model::SolidOperation::Intersect {
                                "Overlap"
                            } else {
                                "Cut body"
                            },
                        ))
                        .children(
                            removed.map(|piece| result_panel(kit, piece, "Removed material")),
                        );
                }
                if let Some(issue) = issue {
                    step = step.child(issue_label(kit, issue));
                }
                steps.push((feature.declaration.start, step));
                continue;
            }

            if matches!(feature.geometry, model::Geometry::Imported(_)) {
                let mut step = col()
                    .w_full()
                    .gap(4.0)
                    .key(format!("history-imported-{binding}"))
                    .child(
                        text(format!("Imported Geometry · {}", feature.body.name))
                            .font(type_::BODY)
                            .color(theme.text),
                    )
                    .child(
                        text("Embedded mesh · no editable feature history")
                            .font(type_::LABEL)
                            .color(theme.text_secondary)
                            .wrap(),
                    );
                if let Some(issue) = issue {
                    step = step.child(issue_label(kit, issue));
                }
                steps.push((feature.declaration.start, step));
                continue;
            }

            let key = if binding == "body_1"
                && matches!(feature.geometry, model::Geometry::Extrude { .. })
            {
                "history-extrusion".to_owned()
            } else {
                format!("history-body-{binding}")
            };
            let mut step = col().w_full().gap(4.0).child(step_header(
                id,
                binding,
                &key,
                open,
                &format!(
                    "{} · {}{}",
                    feature.operation(),
                    feature.body.name,
                    if model.treatment_suppression(binding) == Some(true) {
                        " (suppressed)"
                    } else {
                        ""
                    }
                ),
                issue.is_some(),
                kit,
            ));
            if open {
                match &feature.geometry {
                    model::Geometry::Imported(_) => {
                        unreachable!("imported geometry has no editable fields")
                    }
                    model::Geometry::Extrude { .. }
                    | model::Geometry::SolidExtrude { .. }
                    | model::Geometry::WallMove { .. }
                    | model::Geometry::MoveFace { .. } => {
                        let label = match &feature.geometry {
                            model::Geometry::SolidExtrude { face, .. } => {
                                Some(format!("Face · {}", face.name()))
                            }
                            model::Geometry::WallMove { wall, .. } => {
                                Some(format!("Wall · {}", wall[0]))
                            }
                            model::Geometry::MoveFace { faces, .. } => Some(
                                faces
                                    .iter()
                                    .map(model::MoveHandle::label)
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            ),
                            _ => None,
                        };
                        if let Some(label) = label {
                            step = step
                                .child(text(label).font(type_::BODY).color(theme.text_secondary));
                        }
                        step = step.child(property(
                            tab,
                            kit,
                            &model,
                            Field::Distance(binding.clone()),
                            "Distance",
                        ));
                    }
                    model::Geometry::SeamTreatment {
                        references, kind, ..
                    } => {
                        step = step
                            .child(
                                text(match references.as_slice() {
                                    [one] => one.label(),
                                    many => format!("{} straight seams", many.len()),
                                })
                                .font(type_::BODY)
                                .color(theme.text_secondary),
                            )
                            .child(property(
                                tab,
                                kit,
                                &model,
                                Field::Distance(binding.clone()),
                                kind.field(),
                            ));
                    }
                    model::Geometry::RimTreatment {
                        kind,
                        openings,
                        planar,
                        ..
                    } => {
                        step = step
                            .child(
                                text(if let Some(planar) = planar {
                                    planar.label()
                                } else {
                                    match openings.as_slice() {
                                        [] => "Top outer rim".into(),
                                        [opening] if opening.end.is_some() => {
                                            "Rounded slot end".into()
                                        }
                                        [_] => "Top opening rim".into(),
                                        many => format!("{} opening rims", many.len()),
                                    }
                                })
                                .font(type_::BODY)
                                .color(theme.text_secondary),
                            )
                            .child(property(
                                tab,
                                kit,
                                &model,
                                Field::Distance(binding.clone()),
                                kind.field(),
                            ));
                    }
                    model::Geometry::EdgeTreatment { edges, kind, .. } => {
                        for edge in edges {
                            let [a, b] = edge.faces().map(model::BoxFace::name);
                            step = step.child(
                                text(format!("{a} · {b}"))
                                    .font(type_::BODY)
                                    .color(theme.text_secondary),
                            );
                        }
                        step = step.child(property(
                            tab,
                            kit,
                            &model,
                            Field::Distance(binding.clone()),
                            kind.field(),
                        ));
                    }
                    model::Geometry::Cylinder { .. } => {
                        for (i, label) in
                            ["X", "Y", "Z", "Radius", "Height"].into_iter().enumerate()
                        {
                            step = step.child(property(
                                tab,
                                kit,
                                &model,
                                Field::BoxCoordinate(binding.clone(), i),
                                label,
                            ));
                        }
                    }
                    model::Geometry::Box { at, .. } => {
                        for (i, label) in ["X", "Y", "Z", "Width", "Depth", "Height"]
                            .into_iter()
                            .enumerate()
                        {
                            if i >= 3 || at.is_some() {
                                step = step.child(property(
                                    tab,
                                    kit,
                                    &model,
                                    Field::BoxCoordinate(binding.clone(), i),
                                    label,
                                ));
                            }
                        }
                    }
                    model::Geometry::Pattern { axes, .. } => {
                        for (i, axis) in axes.iter().enumerate() {
                            let Some(axis) = axis else { continue };
                            let count = ["X Count", "Y Count", "Z Count"][i];
                            let distance = if axis.total {
                                ["X Distance", "Y Distance", "Z Distance"][i]
                            } else {
                                ["X Spacing", "Y Spacing", "Z Spacing"][i]
                            };
                            step = step
                                .child(property(
                                    tab,
                                    kit,
                                    &model,
                                    Field::PatternAxis(binding.clone(), i, false),
                                    count,
                                ))
                                .child(property(
                                    tab,
                                    kit,
                                    &model,
                                    Field::PatternAxis(binding.clone(), i, true),
                                    distance,
                                ));
                        }
                    }
                    model::Geometry::Split { .. } | model::Geometry::Boolean { .. } => {
                        unreachable!()
                    }
                }
                let result = match feature.geometry {
                    model::Geometry::SolidExtrude { mode, .. } => mode.label(),
                    model::Geometry::WallMove { .. } => "Add to Body",
                    model::Geometry::MoveFace { .. } => "Resize body",
                    model::Geometry::EdgeTreatment {
                        kind: model::EdgeTreatment::Chamfer,
                        ..
                    }
                    | model::Geometry::SeamTreatment {
                        kind: model::EdgeTreatment::Chamfer,
                        ..
                    }
                    | model::Geometry::RimTreatment {
                        kind: model::EdgeTreatment::Chamfer,
                        ..
                    } => "Chamfered body",
                    model::Geometry::EdgeTreatment {
                        kind: model::EdgeTreatment::Fillet,
                        ..
                    }
                    | model::Geometry::SeamTreatment {
                        kind: model::EdgeTreatment::Fillet,
                        ..
                    }
                    | model::Geometry::RimTreatment {
                        kind: model::EdgeTreatment::Fillet,
                        ..
                    } => "Rounded body",
                    _ => "New Body",
                };
                let suppression = model.treatment_suppression(binding);
                let result = if suppression == Some(true) {
                    "Unchanged input body"
                } else {
                    result
                };
                step = step.child(result_panel(kit, feature, result));
                if let Some(suppressed) = suppression {
                    step = step.child(treatment_history_actions(
                        tab, kit, &model, binding, suppressed,
                    ));
                }
            }
            if let Some(issue) = issue {
                step = step.child(issue_label(kit, issue));
                if !issue.blocked
                    && let model::Geometry::Extrude {
                        sketch,
                        face: Some(_),
                        ..
                    } = &feature.geometry
                {
                    let name = sketch.clone();
                    let binding = binding.clone();
                    step = step.child(
                        Button::new("Reselect Face")
                            .on_press({
                                let binding = binding.clone();
                                move |state: &mut State| {
                                    if let Some(tab) = state.tabs.get_mut(id) {
                                        sketch_faces::begin(tab, &name, binding.clone());
                                    }
                                }
                            })
                            .build(kit)
                            .key(format!("model-reselect-{binding}")),
                    );
                }
            }
            steps.push((feature.declaration.start, step));
        }
        if steps.is_empty() {
            list = list.child(
                text("Draw a rectangle or add a box to start.")
                    .font(type_::BODY)
                    .color(theme.text_secondary),
            );
        }
        steps.sort_by_key(|(start, _)| *start);
        for (_, step) in steps {
            list = list.child(step);
        }
    } else {
        list = list.child(
            text("Fix the source to edit its steps.")
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    if let Some(error) = &tab.model_ui.error {
        list = list.child(text(error.clone()).font(type_::BODY).color(theme.text));
    }
    if tab.preview.failed {
        list = list.child(
            text(tab.preview.message.clone())
                .font(type_::BODY)
                .color(theme.text_secondary),
        );
    }
    let close = close_button(
        kit,
        "model-history-close",
        "Close History",
        move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                tab.model_ui.history = false;
            }
        },
    );
    drawer(kit, "model-history", "History", 246.0, close, list)
}

fn result_panel(kit: &Kit, feature: &model::Feature, kind: &str) -> El {
    let theme = tok::theme(true);
    let binding = &feature.binding;
    let key = if binding == "body_1" {
        "history-result".to_owned()
    } else {
        format!("history-result-{binding}")
    };
    col()
        .key(key)
        .w_full()
        .gap(5.0)
        .padding(8.0)
        .radius(6.0)
        .fill(kit.c.layer_02)
        .child(text("Result").font(type_::BODY).color(theme.text_secondary))
        .child(text(kind).font(type_::BODY).color(theme.text))
}

fn drawer(kit: &Kit, key: &str, title: &str, width: f32, close: El, content: El) -> El {
    let theme = tok::theme(true);
    let pane = col()
        .key(key)
        .w(width)
        .min_w(0.0)
        .shrink()
        .h_full()
        .gap(9.0)
        .padding(10.0)
        .fill(kit.c.layer_01)
        .radius(9.0)
        .border(1.0, theme.card_border)
        .hit()
        .child(
            row()
                .items_center()
                .gap(6.0)
                .child(text(title).grow(1.0).font(type_::TITLE).color(theme.text))
                .child(close),
        )
        .child(
            col()
                .w_full()
                .h(0.0)
                .min_h(0.0)
                .grow(1.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        );
    kit.elevate(pane, &kit.elevation.floating)
}

fn issue_label(kit: &Kit, issue: &scadence_openscad::StepIssue) -> El {
    text(&issue.message)
        .font(type_::BODY)
        .color(kit.c.danger.fg)
        .wrap()
}

fn treatment_history_actions(
    tab: &Tab,
    kit: &Kit,
    model: &model::Model,
    binding: &str,
    suppressed: bool,
) -> El {
    let tab_id = tab.id;
    let edit_button = |label, key, remove| {
        let binding = binding.to_owned();
        Button::new(label)
            .on_press(move |state: &mut State, tx: &mut Tx| {
                let Some(tab) = state.tabs.get_mut(tab_id) else {
                    return;
                };
                let change = model::read(&tab.document.edit.text)
                    .ok()
                    .and_then(|current| {
                        if remove {
                            current
                                .removable_treatment(&binding)
                                .map(|range| (range, String::new()))
                        } else {
                            current.treatment_toggle(&tab.document.edit.text, &binding)
                        }
                    });
                if let Some((range, replacement)) = change {
                    cancel_tools(tab);
                    let edit = &mut tab.document.edit;
                    edit.set_selection(range.start, range.end);
                    edit.insert_user(&replacement);
                    if remove {
                        tab.model_ui.open_history = None;
                    }
                    tab.model_ui.error = None;
                    files::sync_title(state, tx);
                }
            })
            .build(kit)
            .key(key)
    };
    let mut actions = col()
        .gap(4.)
        .key("history-treatment-actions")
        .child(edit_button(
            if suppressed { "Resume" } else { "Suppress" },
            "history-suppress-step",
            false,
        ));
    if model.removable_treatment(binding).is_some() {
        actions = actions.child(edit_button("Remove Step", "history-remove-step", true));
    } else {
        actions = actions.child(
            text("Later steps use this result. Suppress it instead.")
                .font(type_::BODY)
                .color(kit.c.text_muted)
                .wrap()
                .key("history-remove-in-use"),
        );
    }
    actions
}

fn step_header(
    id: crate::tabs::TabId,
    binding: &str,
    key: &str,
    open: bool,
    name: &str,
    warning: bool,
    kit: &Kit,
) -> El {
    let icon_key = format!("{key}-error");
    let binding = binding.to_owned();
    let button = Button::new(name)
        .expanded(open)
        .on_press(move |state: &mut State| {
            if let Some(tab) = state.tabs.get_mut(id) {
                let next =
                    (tab.model_ui.open_history.as_ref() != Some(&binding)).then(|| binding.clone());
                tab.model_ui.inspected_extrude = next.clone();
                tab.model_ui.open_history = next;
            }
        })
        .build(kit)
        .justify_start()
        .w_full()
        .key(key);
    if warning {
        row()
            .w_full()
            .items_center()
            .gap(5.)
            .child(text("⚠").color(kit.c.danger.fg).key(icon_key))
            .child(button)
    } else {
        button
    }
}

fn property(tab: &Tab, kit: &Kit, model: &model::Model, field: Field, label: &'static str) -> El {
    let id = tab.id;
    let help = match &field {
        Field::PatternAxis(.., false) => Some("Count includes the original."),
        Field::Distance(_) => Some("Millimeters. Expressions are allowed."),
        _ => None,
    };
    let value = field
        .named_item(model)
        .map(|item| item.name.as_str())
        .unwrap_or_else(|| {
            field
                .span(model)
                .map_or("", |range| &tab.document.edit.text[range])
        });
    let initial = TextEdit::new(value);
    let edit = tab
        .model_ui
        .fields
        .get(&field)
        .map_or(&initial, |draft| &draft.text);
    let label_key = label.to_ascii_lowercase().replace(' ', "-");
    let key = if let Field::Drawing(id, drawing, _) = &field
        && (model
            .sketches
            .first()
            .is_none_or(|sketch| sketch.item.id != *id)
            || *drawing != 0)
    {
        format!("history-{label_key}-{id}-{drawing}")
    } else if field.suffix().is_empty() {
        format!("history-{label_key}")
    } else {
        format!("history-{label_key}-{}", field.suffix())
    };
    let blur = field.clone();
    let submit = field.clone();
    let input = TextInput::new(edit)
        .label(label)
        .on_edit_opt(move |state: &mut State| {
            let tab = state.tabs.get_mut(id)?;
            if !tab.model_ui.fields.contains_key(&field) {
                edit_field(tab, field.clone());
            }
            tab.model_ui
                .fields
                .get_mut(&field)
                .map(|draft| &mut draft.text)
        })
        .on_submit(move |s: &mut State, tx: &mut Tx| apply_field(s, id, &submit, tx))
        .on_blur(move |s: &mut State, tx: &mut Tx| apply_field(s, id, &blur, tx))
        .build(kit)
        .w_full()
        .key(key);
    parameters::form_field(kit, label, input, help)
}
