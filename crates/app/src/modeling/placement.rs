use super::*;
use crate::preview::{Framing, Projection};

pub(super) enum Tool {
    Box(Option<String>),
    Line(String),
}

pub(super) struct Placement {
    tool: Tool,
    revision: crate::tabs::RenderRevision,
    start: Option<Position>,
    hover: Option<Position>,
}

struct Position {
    world: [f64; 3],
    source: String,
    kind: Option<model::face::SnapKind>,
}

const BOX_SIZE: [i32; 3] = [14, 12, 10];

pub(super) fn start(tab: &mut Tab, tool: Tool, tx: &mut Tx) {
    cancel_tools(tab);
    tab.model_ui.error = None;
    tab.camera.framing.get_or_insert(Framing::SKETCH);
    tab.model_ui.placement = Some(Placement {
        tool,
        revision: tab.render_revision(),
        start: None,
        hover: None,
    });
    tx.focus("preview-surface", false);
}

pub fn active(tab: &Tab) -> bool {
    tab.model_ui
        .placement
        .as_ref()
        .is_some_and(|p| p.revision == tab.render_revision())
}

type SnapHover = ([f64; 3], model::face::SnapKind);

pub(super) fn line(tab: &Tab) -> Option<(&str, Option<SnapHover>)> {
    let placement = tab.model_ui.placement.as_ref().filter(|_| active(tab))?;
    let Tool::Line(id) = &placement.tool else {
        return None;
    };
    let hover = placement
        .hover
        .as_ref()
        .and_then(|position| Some((position.world, position.kind?)));
    Some((id, hover))
}

pub(super) fn controls(tab: &Tab, kit: &Kit) -> El {
    let id = tab.id;
    let p = tab.model_ui.placement.as_ref().unwrap();
    let label = if tab.camera.pitch.sin().abs() < 0.05 {
        "Orbit to see the placement plane"
    } else {
        match (&p.tool, &p.start) {
            (Tool::Box(_), _) => "Pick the box base corner",
            (Tool::Line(_), None) => "Pick the line start",
            (Tool::Line(_), Some(_)) => "Pick the line end",
        }
    };
    col()
        .gap(4.0)
        .child(
            text(label)
                .font(type_::BODY)
                .color(tok::theme(true).text_secondary)
                .key("model-placement-hint"),
        )
        .child(
            action("Cancel Placement", Glyph::Cancel)
                .on_press(move |s: &mut State| {
                    if let Some(tab) = s.tabs.get_mut(id) {
                        cancel_tools(tab);
                    }
                })
                .build(kit, "model-cancel-placement"),
        )
}

fn at(tab: &Tab, point: [f32; 2], size: [f32; 2]) -> Option<Position> {
    let p = tab
        .model_ui
        .placement
        .as_ref()
        .filter(|p| p.revision == tab.render_revision())?;
    let sketch = match &p.tool {
        Tool::Box(id) => id.as_deref(),
        Tool::Line(id) => Some(id.as_str()),
    };
    let outline = match sketch {
        Some(id) => Some(sketch_faces::outline(tab, id)?),
        None => None,
    };
    let [u, v, z] = outline.map_or([0.; 3], |o| o.origin);
    let projection = Projection::current(tab, size);
    let snap_line = matches!(p.tool, Tool::Line(_)) && !tab.model_ui.snap_disabled;
    if snap_line && let Some((site, world)) = snapping::pick(outline?, projection, point) {
        return Some(Position {
            world,
            source: site.source.clone(),
            kind: Some(site.kind),
        });
    }
    let [x, y] = projection.on_plane(point, z)?;
    let local = [x - u, y - v];
    if matches!(p.tool, Tool::Line(_)) {
        if snap_line
            && let Some((edge, t, [a, b])) = outline?.topology.as_ref().and_then(|topology| {
                topology.snap(local, 7. * projection.world_per_pixel([x, y, z]))
            })
        {
            return Some(Position {
                world: [u + a, v + b, z],
                source: format!("{{ edge: {edge:?}, t: {t:.10} }}"),
                kind: None,
            });
        }
        let [a, b] = local.map(round);
        Some(Position {
            world: [u + a, v + b, z],
            source: format!("[{a},{b}]"),
            kind: None,
        })
    } else {
        let [x, y] = [x, y].map(round);
        Some(Position {
            world: [x, y, z],
            source: format!("[{x},{y},{z}]"),
            kind: None,
        })
    }
}

fn round(n: f64) -> f64 {
    (n * 100.).round() / 100.
}

pub fn hover(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) {
    let next = at(tab, point, size);
    if let Some(p) = &mut tab.model_ui.placement {
        p.hover = next;
    }
}

pub fn clear_hover(tab: &mut Tab) {
    if let Some(p) = &mut tab.model_ui.placement {
        p.hover = None;
    }
}

pub fn click(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) -> bool {
    let Some(end) = at(tab, point, size) else {
        return false;
    };
    let mut p = tab.model_ui.placement.take().unwrap();
    match p.tool {
        Tool::Box(_) => {
            let Ok(model) = model::read(&tab.document.edit.text) else {
                return false;
            };
            let binding = model.next_body();
            append(
                tab,
                &format!(
                    "\nconst {binding} = box({{ at: {}, size: {BOX_SIZE:?} }});\n",
                    end.source
                ),
            );
            true
        }
        Tool::Line(ref sketch) => {
            if let Some(start) = &p.start {
                let [x, y, _] = start.world;
                if (x - end.world[0]).hypot(y - end.world[1]) >= 0.01 {
                    return sketch_faces::add_line(tab, sketch, &start.source, &end.source);
                }
            } else {
                p.start = Some(end);
            }
            tab.model_ui.placement = Some(p);
            false
        }
    }
}

pub(super) fn paint(tab: &Tab, mut shape: Shape, projection: Projection) -> Shape {
    let Some(p) = tab.model_ui.placement.as_ref().filter(|_| active(tab)) else {
        return shape;
    };
    let ink = rune::Color {
        r: 0.23,
        g: 0.72,
        b: 1.,
        a: 0.95,
    };
    if let (Tool::Box(_), Some(end)) = (&p.tool, &p.hover) {
        let [x, y, z] = end.world;
        let [w, d, h] = BOX_SIZE.map(f64::from);
        let base = [[x, y, z], [x + w, y, z], [x + w, y + d, z], [x, y + d, z]];
        let top = base.map(|[x, y, z]| [x, y, z + h]);
        for path in [base, top] {
            shape = shape.stroke(
                path.into_iter()
                    .chain([path[0]])
                    .map(|p| projection.screen(p))
                    .collect::<Vec<_>>(),
                1.4,
                ink,
            );
        }
        for (a, b) in base.into_iter().zip(top) {
            shape = shape.stroke(vec![projection.screen(a), projection.screen(b)], 1.4, ink);
        }
    }
    if let Some(start) = &p.start {
        let [x, y] = projection.screen(start.world);
        shape = shape
            .stroke(vec![[x - 4., y], [x + 4., y]], 1.5, ink)
            .stroke(vec![[x, y - 4.], [x, y + 4.]], 1.5, ink);
        if let Some(end) = &p.hover {
            shape = shape.stroke(vec![[x, y], projection.screen(end.world)], 1.6, ink);
        }
    } else if let Some(end) = &p.hover
        && end.kind.is_none()
    {
        let [x, y] = projection.screen(end.world);
        shape = shape
            .stroke(vec![[x - 4., y], [x + 4., y]], 1.5, ink)
            .stroke(vec![[x, y - 4.], [x, y + 4.]], 1.5, ink);
    }
    shape
}
