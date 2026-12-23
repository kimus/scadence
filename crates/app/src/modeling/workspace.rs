use rune::{Color, Key, KeyEvent};
use rune_kit_core::{IconButtonVariant, TextInput};

use super::*;

#[derive(Default)]
pub(super) enum Workspace {
    #[default]
    Modeling,
    Planes,
    Sketch(Box<Sketching>),
}

pub(super) struct Sketching {
    id: Option<String>,
    origin: [f64; 3],
    tool: Option<Tool>,
    start: Option<Point>,
    hover: Option<Point>,
    dimensions: [TextEdit; 2],
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Line,
    Rectangle,
}

struct Point {
    world: [f64; 3],
    source: String,
    kind: Option<model::face::SnapKind>,
}

impl Sketching {
    fn cancel_draft(&mut self) -> bool {
        self.hover = None;
        self.dimensions = Default::default();
        self.start.take().is_some()
    }

    fn preview_dimensions(&self) -> [f64; 2] {
        match (&self.start, &self.hover) {
            (Some(start), Some(end)) => {
                [0, 1].map(|i| round(2. * (end.world[i] - start.world[i]).abs()))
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

pub(super) fn origin(tab: &Tab) -> [f64; 3] {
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
        tab.model_ui.workspace = Workspace::Planes;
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
    if matches!(tab.model_ui.workspace, Workspace::Planes)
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
        Workspace::Planes => rail.child(exit_button(kit, id, "Cancel")),
        Workspace::Sketch(s) => {
            let name =
                s.id.as_deref()
                    .and_then(|id| {
                        let m = model::read(&tab.document.edit.text).ok()?;
                        Some(m.sketch(id)?.item.name.clone())
                    })
                    .unwrap_or_else(|| "New Sketch".into());
            rail = rail
                .child(exit_button(kit, id, "Exit Sketching [Esc]"))
                .child(
                    text(format!("{name} · XY"))
                        .font(type_::BODY)
                        .color(kit.c.text_muted)
                        .key("sketch-active-plane"),
                );
            for (tool, label, glyph, key) in [
                (Tool::Line, "Line  [L]", Glyph::Line, "model-sketch-line"),
                (
                    Tool::Rectangle,
                    "Rectangle  [R]",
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
                let labels = col()
                    .gap(0.)
                    .inert()
                    .child(text(label).font(type_::BODY).color(kit.c.text_base))
                    .children((tool == Tool::Rectangle).then(|| {
                        text("Center")
                            .font(rune::TextStyle::new(11., 400.))
                            .color(kit.c.text_muted)
                    }));
                rail = rail.child(
                    row()
                        .gap(8.)
                        .items_center()
                        .key(format!("{key}-row"))
                        .child(a.button.build(kit).key(key))
                        .child(labels),
                );
            }
            rail
        }
    }
}

fn exit_button(kit: &Kit, id: crate::tabs::TabId, label: &'static str) -> El {
    action(label, Glyph::Cancel)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            if let Some(tab) = s.tabs.get_mut(id) {
                tab.model_ui.workspace = Workspace::Modeling;
                tx.focus("preview-surface", false);
            }
        })
        .build(kit, "sketch-exit")
}

fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}

fn point(tab: &Tab, screen: [f32; 2], size: [f32; 2]) -> Option<Point> {
    let sketch = current(tab)?;
    let tool = sketch.tool?;
    let projection = Projection::current(tab, size);
    let world_origin @ [u, v, z] = origin(tab);
    let [x, y] = projection.on_plane(screen, z)?;
    let local = [x - u, y - v];
    let fixed = |[a, b]: [f64; 2]| Point {
        world: [u + a, v + b, z],
        source: format!("[{a},{b}]"),
        kind: None,
    };
    if !tab.model_ui.snap_disabled {
        let distance = |world| {
            let [a, b] = projection.screen(world);
            (a - screen[0]).hypot(b - screen[1])
        };
        let origin_distance = distance(world_origin);
        let outline = sketch
            .id
            .as_deref()
            .and_then(|id| sketch_faces::outline(tab, id));
        if let Some((site, world)) = outline.and_then(|o| snapping::pick(o, projection, screen))
            && distance(world) < origin_distance
        {
            let mut p = fixed(site.point);
            if tool == Tool::Line {
                p.source = site.source.clone();
            }
            p.world = world;
            p.kind = Some(site.kind);
            return Some(p);
        }
        if origin_distance <= 7. {
            return Some(fixed([0.; 2]));
        }
        if let Some((edge, t, xy)) = outline
            .and_then(|o| o.topology.as_ref())
            .and_then(|topology| topology.snap(local, 7. * projection.world_per_pixel([x, y, z])))
        {
            let mut p = fixed(xy);
            if tool == Tool::Line {
                p.source = format!("{{ edge: {edge:?}, t: {t:.10} }}");
            }
            return Some(p);
        }
    }
    Some(fixed(local.map(round)))
}

pub fn hover(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) {
    let point = point(tab, screen, size);
    if let Some(sketch) = current_mut(tab) {
        sketch.hover = point;
    }
}

pub fn clear_hover(tab: &mut Tab) {
    if let Some(s) = current_mut(tab)
        && s.start.is_none()
    {
        s.hover = None;
    }
}

pub fn click(tab: &mut Tab, screen: [f32; 2], size: [f32; 2]) -> bool {
    let Some(point) = point(tab, screen, size) else {
        return false;
    };
    let s = current_mut(tab).unwrap();
    if s.start.is_none() {
        s.start = Some(point);
        return false;
    }
    s.hover = Some(point);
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
            if (start.world[0] - end.world[0]).hypot(start.world[1] - end.world[1]) < 0.01 {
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
            let [u, v, _] = origin(tab);
            let [x, y, _] = start.world;
            let [a, b] = [x - u - w / 2., y - v - h / 2.];
            (
                "rectangle",
                format!("rectangle({{ at: [{a}, {b}], size: [{w}, {h}] }})"),
            )
        }
        None => return false,
    };
    let id = s.id.clone();
    let Some(new_id) = sketch_faces::add_drawing(tab, id.as_deref(), prefix, &drawing) else {
        return false;
    };
    let s = current_mut(tab).unwrap();
    s.id = Some(new_id);
    s.cancel_draft();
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

pub fn plane_picker(tab: &Tab, kit: &Kit) -> Option<El> {
    if !matches!(tab.model_ui.workspace, Workspace::Planes) {
        return None;
    }
    let id = tab.id;
    Some(
        col()
            .key("sketch-plane-picker")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .center()
            .child(
                Button::new("XY Plane")
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if let Some(tab) = s.tabs.get_mut(id) {
                            begin(tab, None, [0.; 3], tx);
                        }
                    })
                    .build(kit)
                    .size(100., 64.)
                    .key("sketch-plane-xy"),
            ),
    )
}

pub fn hint(tab: &Tab, kit: &Kit) -> Option<El> {
    let label = match &tab.model_ui.workspace {
        Workspace::Planes => "Select a plane to start sketching.",
        Workspace::Sketch(s) => match (s.tool?, s.start.is_some()) {
            (Tool::Line, false) => "Click the start point.",
            (Tool::Line, true) => "Click the end point.",
            (Tool::Rectangle, false) => "Click the center.",
            (Tool::Rectangle, true) => "Click a corner, or enter dimensions and press Return.",
        },
        Workspace::Modeling => return None,
    };
    Some(
        row()
            .key("sketch-tool-hint-overlay")
            .pin(Some(0.), Some(12.), Some(0.), None)
            .justify_center()
            .inert()
            .child(
                text(label)
                    .key("sketch-tool-hint")
                    .font(type_::BODY)
                    .color(kit.c.text_base)
                    .padding(8.)
                    .radius(6.)
                    .fill(kit.c.layer_01),
            ),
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
                        .placeholder(format!("{n} mm"))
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
