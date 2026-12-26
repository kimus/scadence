use rune::{Color, Key, KeyEvent};
use rune_kit_core::{IconButtonVariant, TextInput};
use scadence_openscad::model::{SketchPlane, WorldPlane};

use super::*;

mod constraints;
mod coordinates;

#[derive(Default)]
pub(super) enum Workspace {
    #[default]
    Modeling,
    Planes {
        hovered: Option<WorldPlane>,
        focused: Option<WorldPlane>,
    },
    Sketch(Box<Sketching>),
}

pub(super) struct Sketching {
    id: Option<String>,
    plane: SketchPlane,
    tool: Option<Tool>,
    start: Option<Point>,
    slot_axis: Option<[f64; 2]>,
    arc_start: Option<[f64; 2]>,
    hover: Option<Point>,
    pointer: Option<([f32; 2], [f32; 2])>,
    shift: bool,
    dimensions: [TextEdit; 2],
    constraints: constraints::Controls,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Line,
    FreeLine,
    Rectangle,
    Slot,
    Circle,
    Arc,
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
        self.slot_axis = None;
        self.arc_start = None;
        self.start.take().is_some()
    }

    fn preview_dimensions(&self) -> [f64; 2] {
        if let (Some(center), Some(axis)) = (&self.start, self.slot_axis) {
            let half = axis[0].hypot(axis[1]);
            let width = self.hover.as_ref().map_or(0., |p| {
                let [x, y] = slot_delta(center.local, p.local);
                2. * (x * axis[1] - y * axis[0]).abs() / half
            });
            return [width, 2. * half + width];
        }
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
        let pointer_width = size[0];
        for (value, input) in size.iter_mut().zip(&self.dimensions) {
            if !input.text.trim().is_empty() {
                *value = input.text.trim().parse().ok()?;
            }
        }
        if self.slot_axis.is_some() && self.dimensions[1].text.trim().is_empty() {
            size[1] += size[0] - pointer_width;
        }
        size.iter()
            .all(|n| n.is_finite() && *n > 0.)
            .then_some(size)
    }

    fn slot(&self) -> Option<([f64; 2], f64, f64, f64)> {
        let center = self.start.as_ref()?.local;
        let [dx, dy] = self.slot_axis?;
        let [width, length] = self.size()?;
        (length >= width).then_some((center, width, length, dy.atan2(dx)))
    }
}

fn slot_delta([x, y]: [f64; 2], [u, v]: [f64; 2]) -> [f64; 2] {
    [u - x, v - y]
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

fn plane(tab: &Tab) -> SketchPlane {
    id(tab)
        .and_then(|id| sketch_faces::outline(tab, id))
        .map_or_else(
            || current(tab).map_or_else(SketchPlane::default, |s| s.plane),
            |outline| outline.plane,
        )
}

pub(crate) fn grid_plane(tab: &Tab) -> SketchPlane {
    match tab.model_ui.workspace {
        Workspace::Sketch(_) => plane(tab),
        Workspace::Planes { hovered, focused } => world(hovered.or(focused).unwrap_or_default()),
        Workspace::Modeling => SketchPlane::default(),
    }
}

fn world(orientation: WorldPlane) -> SketchPlane {
    SketchPlane {
        orientation,
        origin: [0.; 3],
    }
}

pub(super) fn snap_hover(tab: &Tab) -> Option<([f64; 3], model::face::SnapKind)> {
    let hover = current(tab)?.hover.as_ref()?;
    Some((hover.world, hover.kind?))
}

fn begin(tab: &mut Tab, id: Option<String>, plane: SketchPlane, tx: &mut Tx) {
    let is_existing = id.is_some();
    tab.model_ui.workspace = Workspace::Sketch(Box::new(Sketching {
        id,
        plane,
        tool: None,
        start: None,
        slot_axis: None,
        arc_start: None,
        hover: None,
        pointer: None,
        shift: tx.mods().shift,
        dimensions: Default::default(),
        constraints: Default::default(),
    }));
    crate::preview::face_plane(tab, is_existing, plane);
    solid_selection::clear(tab);
    tx.focus("preview-surface", false);
}

pub(super) fn enter(tab: &mut Tab, tx: &mut Tx) {
    let selected = tab.model_ui.selection.sketch_target().and_then(|id| {
        let model = model::read(&tab.document.edit.text).ok()?;
        model
            .sketch(id)
            .map(|s| (s.item.id.clone(), s.orientation, s.origin.is_some()))
    });
    cancel_tools(tab);
    tab.model_ui.error = None;
    if let Some((id, orientation, offset)) = selected {
        let plane = if offset {
            let Some(outline) = sketch_faces::outline(tab, &id) else {
                tab.model_ui.error =
                    Some("The sketch plane is not available in the current preview.".into());
                return;
            };
            outline.plane
        } else {
            world(orientation)
        };
        begin(tab, Some(id), plane, tx);
    } else if let Some(orientation) = crate::preview::facing_plane(tab) {
        begin(tab, None, world(orientation), tx);
    } else {
        tab.model_ui.workspace = Workspace::Planes {
            hovered: None,
            focused: None,
        };
        tx.focus(plane_key(WorldPlane::Xy), false);
    }
}

pub fn escape(tab: &mut Tab, tx: &mut Tx) -> bool {
    if !active(tab) {
        return false;
    }
    if let Some(s) = current_mut(tab)
        && s.constraints.active
    {
        if s.constraints.draft.take().is_none() {
            s.constraints.active = false;
        }
        tx.focus("preview-surface", false);
        return true;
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
            s.constraints.active = false;
        }
        tx.focus("preview-surface", false);
    }
}

pub fn key(tab: &mut Tab, event: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(tab.model_ui.workspace, Workspace::Planes { .. })
        && event.key == Key::Enter
        && !tx.key_repeat()
        && let Some(orientation) = WorldPlane::ALL
            .into_iter()
            .find(|&p| tx.focused() == Some(plane_key(p)))
    {
        begin(tab, None, world(orientation), tx);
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
        Key::Text(s) if s.eq_ignore_ascii_case("s") => arm(tab, Tool::Slot, tx),
        Key::Text(s) if s.eq_ignore_ascii_case("c") => arm(tab, Tool::Circle, tx),
        Key::Text(s) if s.eq_ignore_ascii_case("a") => arm(tab, Tool::Arc, tx),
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
                    text(format!("{name} · {}", s.plane.orientation.label()))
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
                (Tool::Slot, "Slot", "S", Glyph::Slot, "model-slot"),
                (Tool::Circle, "Circle", "C", Glyph::Slot, "model-circle"),
                (Tool::Arc, "Arc", "A", Glyph::Slot, "model-arc"),
                (
                    Tool::FreeLine,
                    "Free Line",
                    "",
                    Glyph::Line,
                    "model-sketch-free-line",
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
                    (!shortcut.is_empty()).then_some(shortcut),
                    (tool == Tool::Rectangle).then_some("Center"),
                ));
            }
            rail = rail.child(constraints::panel(tab, kit, s));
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
    if current(tab).is_some_and(|s| s.constraints.active) {
        constraints::pick(tab, screen, size);
        return false;
    }
    hover(tab, screen, size);
    let Some(s) = current_mut(tab) else {
        return false;
    };
    let Some(start) = s.start.as_ref() else {
        s.start = s.hover.take();
        refresh_pointer(tab);
        return false;
    };
    if s.tool == Some(Tool::Arc) && s.arc_start.is_none() {
        if let Some(end) = &s.hover {
            let [dx, dy] = slot_delta(start.local, end.local);
            if dx.hypot(dy) > 1e-7 {
                s.arc_start = Some(end.local);
            }
        }
        return false;
    }
    if s.tool == Some(Tool::Slot) && s.slot_axis.is_none() {
        if let Some(end) = &s.hover {
            let [dx, dy] = slot_delta(start.local, end.local);
            if dx.hypot(dy) > 1e-7 {
                s.slot_axis = Some([dx, dy]);
            }
        }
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
        Some(Tool::Line | Tool::FreeLine) => {
            let Some(end) = s.hover.as_ref() else {
                return false;
            };
            if (start.local[0] - end.local[0]).hypot(start.local[1] - end.local[1]) <= 1e-7 {
                return false;
            }
            let (a, b) = if s.tool == Some(Tool::FreeLine) {
                (format!("{:?}", start.local), format!("{:?}", end.local))
            } else {
                (start.source.clone(), end.source.clone())
            };
            ("line", format!("line({{ from: {a}, to: {b} }})"))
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
        Some(Tool::Slot) => {
            let Some(([x, y], width, length, angle)) = s.slot() else {
                return false;
            };
            let angle = angle.to_degrees();
            (
                "slot",
                format!(
                    "slot({{ at: [{x}, {y}], width: {width}, length: {length}, angle: {angle} }})"
                ),
            )
        }
        Some(Tool::Circle) => {
            let Some(end) = s.hover.as_ref() else {
                return false;
            };
            let [dx, dy] = slot_delta(start.local, end.local);
            let radius = dx.hypot(dy);
            if radius <= 1e-7 {
                return false;
            }
            (
                "circle",
                format!("circle({{ at: {:?}, radius: {radius} }})", start.local),
            )
        }
        Some(Tool::Arc) => {
            let Some((from, to, clockwise)) = arc(s) else {
                return false;
            };
            (
                "arc",
                format!(
                    "arc({{ at: {:?}, from: {from:?}, to: {to:?}, clockwise: {clockwise} }})",
                    start.local
                ),
            )
        }
        None => return false,
    };
    let id = s.id.clone();
    let orientation = s.plane.orientation;
    let Some((new_id, key)) =
        sketch_faces::add_drawing(tab, id.as_deref(), orientation, prefix, &drawing)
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

fn arc(s: &Sketching) -> Option<([f64; 2], [f64; 2], bool)> {
    let c = s.start.as_ref()?.local;
    let a = s.arc_start?;
    let [ux, uy] = slot_delta(c, a);
    let [vx, vy] = slot_delta(c, s.hover.as_ref()?.local);
    let d = vx.hypot(vy);
    if d <= 1e-7 {
        return None;
    }
    let r = ux.hypot(uy);
    let b = [c[0] + r * vx / d, c[1] + r * vy / d];
    let [dx, dy] = slot_delta(a, b);
    (dx.hypot(dy) > 1e-7).then_some((a, b, ux * vy - uy * vx < 0.))
}

const DIMENSIONS: [&str; 2] = ["sketch-width", "sketch-height"];

fn dimensions_visible(tab: &Tab) -> bool {
    current(tab).is_some_and(|s| {
        (s.tool == Some(Tool::Rectangle) && s.start.is_some()) || s.slot_axis.is_some()
    })
}

pub fn enter_dimension(tab: &mut Tab, tx: &mut Tx) -> bool {
    if !dimensions_visible(tab) || tx.focused() != Some("preview-surface") {
        return false;
    }
    commit(tab)
}

fn plane_key(plane: WorldPlane) -> &'static str {
    match plane {
        WorldPlane::Xy => "sketch-plane-xy",
        WorldPlane::Xz => "sketch-plane-xz",
        WorldPlane::Yz => "sketch-plane-yz",
    }
}

#[derive(Clone, Copy)]
struct PlaneTile {
    plane: SketchPlane,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl PlaneTile {
    fn new(projection: Projection, orientation: WorldPlane) -> Self {
        let plane = world(orientation);
        let unit = projection.world_per_pixel(plane.origin);
        let eye = projection
            .ray(projection.screen(plane.origin))
            .direction
            .map(|v| -v);
        let sign = plane.local(eye).map(|d| if d < -1e-8 { -1. } else { 1. });
        let near = sign.map(|n| n * 14. * unit);
        let far = sign.map(|n| n * 102. * unit);
        Self {
            plane,
            lo: std::array::from_fn(|i| near[i].min(far[i])),
            hi: std::array::from_fn(|i| near[i].max(far[i])),
        }
    }

    fn corners(self, projection: Projection) -> [[f32; 2]; 4] {
        let [a, b] = self.lo;
        let [u, v] = self.hi;
        [[a, b], [u, b], [u, v], [a, v]].map(|uv| projection.screen(self.plane.world(uv)))
    }
}

fn pick_plane(
    projection: Projection,
    tiles: [PlaneTile; 3],
    point: [f32; 2],
) -> Option<WorldPlane> {
    let ray = projection.ray(point);
    tiles
        .into_iter()
        .filter_map(|tile| {
            let t = Projection::sketch_depth(ray, tile.plane)?;
            let uv = tile.plane.local(std::array::from_fn(|i| {
                ray.origin[i] + t * ray.direction[i]
            }));
            (0..2)
                .all(|i| (tile.lo[i]..=tile.hi[i]).contains(&uv[i]))
                .then_some((t, tile.plane.orientation))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, plane)| plane)
}

pub fn plane_picker(tab: &Tab, size: [f32; 2]) -> Option<El> {
    let Workspace::Planes { hovered, focused } = tab.model_ui.workspace else {
        return None;
    };
    let id = tab.id;
    let projection = Projection::current(tab, size);
    let tiles = WorldPlane::ALL.map(|plane| PlaneTile::new(projection, plane));
    let highlighted = hovered.or(focused);
    let shape = tiles.iter().fold(Shape::new(), |shape, tile| {
        let a = if highlighted == Some(tile.plane.orientation) {
            0.26
        } else {
            0.10
        };
        shape.fill(
            tile.corners(projection).to_vec(),
            Color {
                a,
                ..Color::srgb(0xbababa)
            },
        )
    });
    let mut picker = col()
        .key("sketch-plane-picker")
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .clip_rounded(0.)
        .child(
            canvas(shape)
                .key("sketch-plane-squares")
                .size(size[0], size[1])
                .pin(Some(0.), Some(0.), None, None)
                .inert(),
        );
    for tile in tiles {
        let orientation = tile.plane.orientation;
        let corners = tile.corners(projection);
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
            pick_plane(projection, tiles, [min[0] + p.x, min[1] + p.y])
        };
        picker = picker.child(
            rune::el()
                .key(plane_key(orientation))
                .label(format!("{} Plane", orientation.label()))
                .hit()
                .focusable(true)
                .no_focus_ring()
                .cursor(if hovered.is_some() {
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
                        plane_hover(s, id, None);
                    }
                })
                .on_focus_change(move |s: &mut State, has_focus, tx| {
                    if let Some(tab) = s.tabs.get_mut(id)
                        && let Workspace::Planes { focused, .. } = &mut tab.model_ui.workspace
                    {
                        if has_focus && tx.focus_visible() {
                            *focused = Some(orientation);
                        } else if *focused == Some(orientation) {
                            *focused = None;
                        }
                    }
                })
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    let picked = tx.press_point().map_or(Some(orientation), hit);
                    if let Some(plane) = picked
                        && let Some(tab) = s.tabs.get_mut(id)
                    {
                        begin(tab, None, world(plane), tx);
                    }
                }),
        );
    }
    Some(picker)
}

fn plane_hover(state: &mut State, id: crate::tabs::TabId, next: Option<WorldPlane>) {
    if let Some(tab) = state.tabs.get_mut(id)
        && let Workspace::Planes { hovered, .. } = &mut tab.model_ui.workspace
    {
        *hovered = next;
    }
}

pub fn hint(tab: &Tab, kit: &Kit) -> Option<El> {
    let label = match &tab.model_ui.workspace {
        Workspace::Planes { .. } => "Select a plane to start sketching.",
        Workspace::Sketch(s) => match (s.tool?, s.start.is_some()) {
            (Tool::Line | Tool::FreeLine, false) => "Click the start point.",
            (Tool::Line | Tool::FreeLine, true) => "Click the end point.",
            (Tool::Circle | Tool::Arc, false) => "Click the center.",
            (Tool::Circle, true) => "Click to set the radius.",
            (Tool::Arc, true) if s.arc_start.is_none() => "Click the arc start.",
            (Tool::Arc, true) => "Click the arc end.",
            (Tool::Rectangle, false) => "Click the center.",
            (Tool::Rectangle, true) => "Click a corner, or enter dimensions and press Return.",
            (Tool::Slot, false) => "Click the slot center.",
            (Tool::Slot, true) if s.slot_axis.is_none() => "Click the center of one rounded end.",
            (Tool::Slot, true) => {
                "Click the side to set width, or enter dimensions and press Return."
            }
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
    let (tool, labels) = if s.tool == Some(Tool::Slot) {
        ("Slot", ["Width", "Length"])
    } else {
        ("Rectangle", ["Width", "Height"])
    };
    for (i, label) in labels.into_iter().enumerate() {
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
                        .label(format!("{tool} {label} in millimeters"))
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
    shape = constraints::paint(tab, s, shape, projection, orange);
    if let Some(start) = &s.start {
        let [x, y] = projection.screen(start.world);
        shape = shape
            .stroke(vec![[x - 4., y], [x + 4., y]], 1.4, orange)
            .stroke(vec![[x, y - 4.], [x, y + 4.]], 1.4, orange);
        if s.tool == Some(Tool::Rectangle) {
            if let Some([w, h]) = s.size() {
                let [x, y] = start.local;
                let [u, v] = [w / 2., h / 2.];
                let plane = plane(tab);
                shape = shape.stroke(
                    [
                        [x - u, y - v],
                        [x + u, y - v],
                        [x + u, y + v],
                        [x - u, y + v],
                        [x - u, y - v],
                    ]
                    .map(|uv| projection.screen(plane.world(uv)))
                    .to_vec(),
                    2.,
                    orange,
                );
            }
        } else if matches!(s.tool, Some(Tool::Circle | Tool::Arc)) {
            let path = if s.tool == Some(Tool::Circle) {
                s.hover.as_ref().map(|end| {
                    let [dx, dy] = slot_delta(start.local, end.local);
                    (dx.hypot(dy), 0., std::f64::consts::TAU)
                })
            } else {
                arc(s).map(|(a, b, cw)| {
                    let [ux, uy] = slot_delta(start.local, a);
                    let [vx, vy] = slot_delta(start.local, b);
                    let from = uy.atan2(ux);
                    let to = vy.atan2(vx);
                    let tau = std::f64::consts::TAU;
                    (
                        ux.hypot(uy),
                        from,
                        if cw {
                            -(from - to).rem_euclid(tau)
                        } else {
                            (to - from).rem_euclid(tau)
                        },
                    )
                })
            };
            if let Some((radius, from, sweep)) = path {
                let plane = plane(tab);
                let path = (0..=48)
                    .map(|i| {
                        let angle = from + sweep * i as f64 / 48.;
                        projection.screen(plane.world([
                            start.local[0] + radius * angle.cos(),
                            start.local[1] + radius * angle.sin(),
                        ]))
                    })
                    .collect::<Vec<_>>();
                shape = shape.stroke(path, 1.6, orange);
            }
        } else if let Some((center, width, length, angle)) = s.slot() {
            let plane = plane(tab);
            let mut outline = Vec::with_capacity(35);
            let radius = width * 0.5;
            let half = length * 0.5 - radius;
            let (sin, cos) = angle.sin_cos();
            for side in 0..2 {
                let offset = if side == 0 { half } else { -half };
                for i in 0..=16 {
                    let a = (side as f64 + i as f64 / 16. - 0.5) * std::f64::consts::PI;
                    let u = offset + radius * a.cos();
                    let v = radius * a.sin();
                    outline.push(projection.screen(
                        plane.world([center[0] + u * cos - v * sin, center[1] + u * sin + v * cos]),
                    ));
                }
            }
            outline.push(outline[0]);
            shape = shape.stroke(outline, 2., orange);
        } else if s.slot_axis.is_none()
            && let Some(end) = &s.hover
        {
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
