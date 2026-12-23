use rune::{Color, Key, KeyEvent};
use rune_kit_core::{IconButtonVariant, TextInput};

use super::*;

mod coordinates;

#[derive(Default)]
pub(super) enum Workspace {
    #[default]
    Modeling,
    Planes {
        hovered: bool,
    },
    Sketch(Box<Sketching>),
}

pub(super) struct Sketching {
    id: Option<String>,
    origin: [f64; 3],
    tool: Option<Tool>,
    start: Option<Point>,
    hover: Option<Point>,
    pointer: Option<([f32; 2], [f32; 2])>,
    shift: bool,
    dimensions: [TextEdit; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Line,
    Rectangle,
}

struct Point {
    local: [f64; 2],
    world: [f64; 3],
    source: String,
    kind: Option<model::face::SnapKind>,
}

impl Sketching {
    fn cancel_draft(&mut self) -> bool {
        self.hover = None;
        self.pointer = None;
        self.dimensions = Default::default();
        self.start.take().is_some()
    }

    fn preview_dimensions(&self) -> [f64; 2] {
        match (&self.start, &self.hover) {
            (Some(start), Some(end)) => {
                let [w, h] = [0, 1].map(|i| 2. * (end.local[i] - start.local[i]).abs());
                if self.shift { [w.max(h); 2] } else { [w, h] }
            }
            _ => [0.; 2],
        }
    }

    fn size(&self) -> Option<[f64; 2]> {
        let mut size = self.preview_dimensions();
        for (value, input) in size.iter_mut().zip(&self.dimensions) {
            if !input.text.trim().is_empty() {
                *value = input.text.trim().parse().ok()?;
            }
        }
        size.iter()
            .all(|n| n.is_finite() && *n > 0.)
            .then_some(size)
    }
}

fn current(tab: &Tab) -> Option<&Sketching> {
    match &tab.model_ui.workspace {
        Workspace::Sketch(sketch) => Some(sketch),
        _ => None,
    }
}

fn current_mut(tab: &mut Tab) -> Option<&mut Sketching> {
    match &mut tab.model_ui.workspace {
        Workspace::Sketch(sketch) => Some(sketch),
        _ => None,
    }
}

pub fn active(tab: &Tab) -> bool {
    !matches!(tab.model_ui.workspace, Workspace::Modeling)
}

pub fn editing(tab: &Tab) -> bool {
    current(tab).is_some()
}

pub fn cursor(tab: &Tab) -> rune::Cursor {
    match current(tab) {
        Some(s) if s.hover.is_some() => rune::Cursor::Hidden,
        Some(s) if s.tool.is_some() => rune::Cursor::Crosshair,
        _ => rune::Cursor::Default,
    }
}

pub fn discard_draft(tab: &mut Tab) {
    if let Some(s) = current_mut(tab) {
        s.cancel_draft();
    }
}

pub(super) fn id(tab: &Tab) -> Option<&str> {
    current(tab)?.id.as_deref()
}

pub(crate) fn origin(tab: &Tab) -> [f64; 3] {
    id(tab)
        .and_then(|id| sketch_faces::outline(tab, id))
        .map_or_else(
            || current(tab).map_or([0.; 3], |s| s.origin),
            |outline| outline.origin,
        )
}

pub(super) fn snap_hover(tab: &Tab) -> Option<([f64; 3], model::face::SnapKind)> {
    let hover = current(tab)?.hover.as_ref()?;
    Some((hover.world, hover.kind?))
}

fn begin(tab: &mut Tab, id: Option<String>, origin: [f64; 3], tx: &mut Tx) {
    let is_existing = id.is_some();
    tab.model_ui.workspace = Workspace::Sketch(Box::new(Sketching {
        id,
        origin,
        tool: None,
        start: None,
        hover: None,
        pointer: None,
        shift: tx.mods().shift,
        dimensions: Default::default(),
    }));
    crate::preview::face_xy(tab, is_existing, origin);
    solid_selection::clear(tab);
    tx.focus("preview-surface", false);
}

pub(super) fn enter(tab: &mut Tab, tx: &mut Tx) {
    let selected = tab.model_ui.selection.single_item().and_then(|id| {
        let model = model::read(&tab.document.edit.text).ok()?;
        model
            .sketch(id)
            .map(|s| (s.item.id.clone(), s.origin.is_some()))
    });
    cancel_tools(tab);
    tab.model_ui.error = None;
    if let Some((id, offset)) = selected {
        let origin = if offset {
            let Some(outline) = sketch_faces::outline(tab, &id) else {
                tab.model_ui.error =
                    Some("The sketch plane is not available in the current preview.".into());
                return;
            };
            outline.origin
        } else {
            [0.; 3]
        };
        begin(tab, Some(id), origin, tx);
    } else if crate::preview::faces_xy(tab) {
        begin(tab, None, [0.; 3], tx);
    } else {
        tab.model_ui.workspace = Workspace::Planes { hovered: false };
        tx.focus("sketch-plane-xy", false);
    }
}

pub fn escape(tab: &mut Tab, tx: &mut Tx) -> bool {
    if !active(tab) {
        return false;
    }
    if !current_mut(tab).is_some_and(Sketching::cancel_draft) {
        tab.model_ui.workspace = Workspace::Modeling;
    }
    tx.focus("preview-surface", false);
    true
}

fn arm(tab: &mut Tab, tool: Tool, tx: &mut Tx) {
    if let Some(s) = current_mut(tab) {
        if s.tool != Some(tool) {
            s.cancel_draft();
            s.tool = Some(tool);
        }
        tx.focus("preview-surface", false);
    }
}

pub fn key(tab: &mut Tab, event: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(tab.model_ui.workspace, Workspace::Planes { .. })
        && tx.focused() == Some("sketch-plane-xy")
        && event.key == Key::Enter
        && !tx.key_repeat()
    {
        begin(tab, None, [0.; 3], tx);
        return true;
    }
    if !editing(tab) || tx.focused() != Some("preview-surface") || tx.key_repeat() {
        return false;
    }
    if event.mods.cmd || event.mods.ctrl || event.mods.alt {
        return false;
    }
    match &event.key {
        Key::Text(s) if s.eq_ignore_ascii_case("l") => arm(tab, Tool::Line, tx),
        Key::Text(s) if s.eq_ignore_ascii_case("r") => arm(tab, Tool::Rectangle, tx),
        Key::Tab if dimensions_visible(tab) => tx.focus(DIMENSIONS[0], false),
        _ => return false,
    }
    true
}

pub(super) fn controls(tab: &Tab, kit: &Kit) -> El {
    let id = tab.id;
    let mut rail = col().gap(4.).key("sketch-workspace-controls");
    match &tab.model_ui.workspace {
        Workspace::Modeling => rail,
        Workspace::Planes { .. } => rail.child(exit_button(kit, id, "Cancel", None)),
        Workspace::Sketch(s) => {
            let name =
                s.id.as_deref()
                    .and_then(|id| {
                        let m = model::read(&tab.document.edit.text).ok()?;
                        Some(m.sketch(id)?.item.name.clone())
                    })
                    .unwrap_or_else(|| "New Sketch".into());
            rail = rail
                .child(exit_button(kit, id, "Exit Sketching", Some("Esc")))
                .child(
                    text(format!("{name} · XY"))
                        .font(type_::BODY)
                        .color(kit.c.text_muted)
                        .key("sketch-active-plane"),
                );
            for (tool, label, shortcut, glyph, key) in [
                (Tool::Line, "Line", "L", Glyph::Line, "model-sketch-line"),
                (
                    Tool::Rectangle,
                    "Rectangle",
                    "R",
                    Glyph::Face,
                    "model-rectangle",
                ),
            ] {
                let mut a = action(label, glyph).on_press(move |s: &mut State, tx: &mut Tx| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        arm(tab, tool, tx);
                    }
                });
                if s.tool == Some(tool) {
                    a.button = a.button.variant(IconButtonVariant::Contrast).pressed(true);
                }
                rail = rail.child(tool_row(
                    kit,
                    a,
                    key,
                    Some(shortcut),
                    (tool == Tool::Rectangle).then_some("Center"),
                ));
            }
            let step = coordinates::display(crate::preview::sketch_grid_step(tab));
            let grid = if tab.model_ui.grid_snap_disabled {
                "Grid off"
            } else {
                "Grid"
            };
            rail = rail.child(
                Button::new(format!("{grid} · {step} mm"))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if let Some(tab) = s.tabs.get_mut(id) {
                            tab.model_ui.grid_snap_disabled = !tab.model_ui.grid_snap_disabled;
                            refresh_pointer(tab);
                            tx.focus("preview-surface", false);
                        }
                    })
                    .build(kit)
                    .key("sketch-grid-snap"),
            );
            rail
        }
    }
}

fn tool_row(kit: &Kit, a: RailAction, key: &str, shortcut: Option<&str>, mode: Option<&str>) -> El {
    let labels = col()
        .inert()
        .child(
            row()
                .gap(5.)
                .items_center()
                .child(
                    text(a.label)
                        .font(type_::BODY)
                        .color(kit.c.text_base)
                        .key(format!("{key}-label")),
                )
                .children(shortcut.map(|shortcut| {
                    text(shortcut)
                        .font(rune::TextStyle::new(10., 500.))
                        .color(kit.c.text_muted)
                        .px(4.)
                        .py(2.)
                        .radius(3.)
                        .fill(kit.c.layer_01)
                        .key(format!("{key}-shortcut"))
                })),
        )
        .children(mode.map(|mode| {
            text(mode)
                .font(rune::TextStyle::new(11., 400.))
                .color(kit.c.text_muted)
        }));
    row()
        .gap(8.)
        .items_center()
        .key(format!("{key}-row"))
        .child(a.button.build(kit).key(key))
        .child(labels)
}

fn exit_button(
    kit: &Kit,
    id: crate::tabs::TabId,
    label: &'static str,
    shortcut: Option<&str>,
) -> El {
    let a = action(label, Glyph::Cancel).on_press(move |s: &mut State, tx: &mut Tx| {
        if let Some(tab) = s.tabs.get_mut(id) {
            tab.model_ui.workspace = Workspace::Modeling;
            tx.focus("preview-surface", false);
        }
    });
    tool_row(kit, a, "sketch-exit", shortcut, None)
}

pub fn hover(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) {
    if let Some(sketch) = current_mut(tab) {
        sketch.pointer = Some((screen, size));
        refresh_pointer(tab);
    }
}

pub fn refresh_pointer(tab: &mut Tab) {
    let point = current(tab).and_then(|s| {
        let (screen, size) = s.pointer?;
        coordinates::point(tab, s, screen, size)
    });
    if let Some(sketch) = current_mut(tab) {
        sketch.hover = point;
    }
}

pub fn modifiers(tab: &mut Tab, shift: bool) {
    if let Some(s) = current_mut(tab)
        && s.shift != shift
    {
        s.shift = shift;
        refresh_pointer(tab);
    }
}

pub fn clear_hover(tab: &mut Tab) {
    if let Some(s) = current_mut(tab)
        && s.start.is_none()
    {
        s.pointer = None;
        s.hover = None;
    }
}

pub fn click(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) -> bool {
    hover(tab, screen, size);
    let Some(s) = current_mut(tab) else {
        return false;
    };
    if s.start.is_none() {
        s.start = s.hover.take();
        refresh_pointer(tab);
        return false;
    }
    commit(tab)
}

fn commit(tab: &mut Tab) -> bool {
    let Some(s) = current(tab) else {
        return false;
    };
    let Some(start) = s.start.as_ref() else {
        return false;
    };
    let (prefix, drawing) = match s.tool {
        Some(Tool::Line) => {
            let Some(end) = s.hover.as_ref() else {
                return false;
            };
            if (start.local[0] - end.local[0]).hypot(start.local[1] - end.local[1]) <= 1e-7 {
                return false;
            }
            (
                "line",
                format!("line({{ from: {}, to: {} }})", start.source, end.source),
            )
        }
        Some(Tool::Rectangle) => {
            let Some([w, h]) = s.size() else {
                return false;
            };
            let [x, y] = start.local;
            let [a, b] = [x - w / 2., y - h / 2.];
            (
                "rectangle",
                format!("rectangle({{ at: [{a}, {b}], size: [{w}, {h}] }})"),
            )
        }
        None => return false,
    };
    let id = s.id.clone();
    let Some((new_id, key)) = sketch_faces::add_drawing(tab, id.as_deref(), prefix, &drawing)
    else {
        return false;
    };
    let s = current_mut(tab).unwrap();
    let next_start = if s.tool == Some(Tool::Line) {
        s.hover.take().map(|mut end| {
            end.source = format!(r#"{{ edge: "{key}.line", t: 1 }}"#);
            end
        })
    } else {
        None
    };
    s.id = Some(new_id);
    s.cancel_draft();
    s.start = next_start;
    true
}

const DIMENSIONS: [&str; 2] = ["sketch-width", "sketch-height"];

fn dimensions_visible(tab: &Tab) -> bool {
    current(tab).is_some_and(|s| s.tool == Some(Tool::Rectangle) && s.start.is_some())
}

pub fn enter_dimension(tab: &mut Tab, tx: &mut Tx) -> bool {
    if !dimensions_visible(tab) || tx.focused() != Some("preview-surface") {
        return false;
    }
    commit(tab)
}

pub fn plane_picker(tab: &Tab, size: [f32; 2]) -> Option<El> {
    let Workspace::Planes { hovered } = tab.model_ui.workspace else {
        return None;
    };
    let id = tab.id;
    let projection = Projection::current(tab, size);
    let unit = projection.world_per_pixel([0.; 3]);
    let [near, far] = [14. * unit, 102. * unit];
    let corners = [
        [near, near, 0.],
        [far, near, 0.],
        [far, far, 0.],
        [near, far, 0.],
    ]
    .map(|p| projection.screen(p));
    let min: [f32; 2] = std::array::from_fn(|i| {
        corners
            .iter()
            .map(|p| p[i])
            .fold(f32::INFINITY, f32::min)
            .clamp(0., size[i])
    });
    let max: [f32; 2] = std::array::from_fn(|i| {
        corners
            .iter()
            .map(|p| p[i])
            .fold(f32::NEG_INFINITY, f32::max)
            .clamp(0., size[i])
    });
    let hit = move |p: rune::PointerEvent| {
        projection
            .on_plane([min[0] + p.x, min[1] + p.y], 0.)
            .is_some_and(|[x, y]| (near..=far).contains(&x) && (near..=far).contains(&y))
    };
    let fill = Color {
        a: if hovered { 0.26 } else { 0.10 },
        ..Color::srgb(0xbababa)
    };
    Some(
        col()
            .key("sketch-plane-picker")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .clip_rounded(0.)
            .child(
                canvas(Shape::new().fill(corners.to_vec(), fill))
                    .size(size[0], size[1])
                    .pin(Some(0.), Some(0.), None, None)
                    .inert(),
            )
            .child(
                rune::el()
                    .key("sketch-plane-xy")
                    .label("XY Plane")
                    .hit()
                    .focusable(true)
                    .no_focus_ring()
                    .cursor(if hovered {
                        rune::Cursor::Pointer
                    } else {
                        rune::Cursor::Default
                    })
                    .pin(Some(min[0]), Some(min[1]), None, None)
                    .size((max[0] - min[0]).max(1.), (max[1] - min[1]).max(1.))
                    .on_pointer_move_local(move |s: &mut State, p, _| {
                        plane_hover(s, id, hit(p));
                    })
                    .on_hover_change(move |s: &mut State, inside, _| {
                        if !inside {
                            plane_hover(s, id, false);
                        }
                    })
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if tx.press_point().is_none_or(hit)
                            && let Some(tab) = s.tabs.get_mut(id)
                        {
                            begin(tab, None, [0.; 3], tx);
                        }
                    }),
            ),
    )
}

fn plane_hover(state: &mut State, id: crate::tabs::TabId, next: bool) {
    if let Some(tab) = state.tabs.get_mut(id)
        && let Workspace::Planes { hovered } = &mut tab.model_ui.workspace
    {
        *hovered = next;
    }
}

pub fn hint(tab: &Tab, kit: &Kit) -> Option<El> {
    let label = match &tab.model_ui.workspace {
        Workspace::Planes { .. } => "Select a plane to start sketching.",
        Workspace::Sketch(s) => match (s.tool?, s.start.is_some()) {
            (Tool::Line, false) => "Click the start point.",
            (Tool::Line, true) => "Click the end point.",
            (Tool::Rectangle, false) => "Click the center.",
            (Tool::Rectangle, true) => "Click a corner, or enter dimensions and press Return.",
        },
        Workspace::Modeling => {
            if !solid_selection::one_face_selected(tab) {
                return None;
            }
            return tab
                .model_ui
                .extrude_face_hint
                .as_deref()
                .map(|message| top_hint(kit, message, "model-extrude-face-hint"));
        }
    };
    Some(top_hint(kit, label, "sketch-tool-hint"))
}

fn top_hint(kit: &Kit, label: &str, key: &str) -> El {
    row()
        .key(format!("{key}-overlay"))
        .pin(Some(0.), Some(12.), Some(0.), None)
        .justify_center()
        .inert()
        .child(
            text(label)
                .key(key)
                .font(type_::BODY)
                .color(kit.c.text_base)
                .padding(8.)
                .radius(6.)
                .fill(kit.c.layer_01),
        )
}

pub fn dimensions(tab: &Tab, kit: &Kit, viewport: [f32; 2]) -> Option<El> {
    if !dimensions_visible(tab) {
        return None;
    }
    let id = tab.id;
    let s = current(tab)?;
    let [x, y] = Projection::current(tab, viewport).screen(s.start.as_ref()?.world);
    let mut fields = row()
        .key("sketch-dimensions")
        .gap(6.)
        .padding(6.)
        .radius(6.)
        .fill(kit.c.layer_01)
        .pin(
            Some((x + 16.).clamp(0., (viewport[0] - 192.).max(0.))),
            Some((y + 16.).clamp(42., (viewport[1] - 72.).max(42.))),
            None,
            None,
        )
        .hit();
    for (i, label) in ["Width", "Height"].into_iter().enumerate() {
        let n = s.preview_dimensions()[i];
        fields = fields.child(
            col()
                .key(DIMENSIONS[i].to_owned() + "-label")
                .gap(2.)
                .child(
                    text(label)
                        .font(rune::TextStyle::new(11., 400.))
                        .color(kit.c.text_muted),
                )
                .child(
                    TextInput::new(&s.dimensions[i])
                        .label(format!("Rectangle {label} in millimeters"))
                        .placeholder(format!("{} mm", coordinates::display(n)))
                        .on_edit_opt(move |s: &mut State| {
                            Some(&mut current_mut(s.tabs.get_mut(id)?)?.dimensions[i])
                        })
                        .on_submit(move |s: &mut State, tx: &mut Tx| {
                            if s.tabs.get_mut(id).is_some_and(commit) {
                                files::sync_title(s, tx);
                                tx.focus("preview-surface", false);
                            }
                        })
                        .build(kit)
                        .w(84.)
                        .key(DIMENSIONS[i]),
                ),
        );
    }
    Some(fields)
}

pub(super) fn paint(tab: &Tab, mut shape: Shape, projection: Projection) -> Shape {
    let Some(s) = current(tab) else {
        return shape;
    };
    let orange = sketch_faces::HIGHLIGHT_INK;
    if let Some(start) = &s.start {
        let [x, y] = projection.screen(start.world);
        shape = shape
            .stroke(vec![[x - 4., y], [x + 4., y]], 1.4, orange)
            .stroke(vec![[x, y - 4.], [x, y + 4.]], 1.4, orange);
        if s.tool == Some(Tool::Rectangle) {
            if let Some([w, h]) = s.size() {
                let [x, y, z] = start.world;
                let [u, v] = [w / 2., h / 2.];
                shape = shape.stroke(
                    [
                        [x - u, y - v, z],
                        [x + u, y - v, z],
                        [x + u, y + v, z],
                        [x - u, y + v, z],
                        [x - u, y - v, z],
                    ]
                    .map(|p| projection.screen(p))
                    .to_vec(),
                    2.,
                    orange,
                );
            }
        } else if let Some(end) = &s.hover {
            shape = shape.stroke(vec![[x, y], projection.screen(end.world)], 1.6, orange);
        }
    }
    if let Some(hover) = &s.hover {
        let [x, y] = projection.screen(hover.world);
        let white = Color::srgb(0xffffff);
        shape = shape
            .stroke(vec![[x - 6., y], [x + 6., y]], 1., white)
            .stroke(vec![[x, y - 6.], [x, y + 6.]], 1., white);
    }
    shape
}
