use super::*;
use crate::preview::{Framing, Projection};

pub(super) struct Placement {
    sketch: Option<String>,
    revision: crate::tabs::RenderRevision,
    hover: Option<[f64; 3]>,
}

const BOX_SIZE: [i32; 3] = [14, 12, 10];

pub(super) fn start(tab: &mut Tab, sketch: Option<String>, tx: &mut Tx) {
    cancel_tools(tab);
    tab.model_ui.error = None;
    tab.camera.framing.get_or_insert(Framing::SKETCH);
    tab.model_ui.placement = Some(Placement {
        sketch,
        revision: tab.render_revision(),
        hover: None,
    });
    tx.focus("preview-surface", false);
}

fn current(tab: &Tab) -> Option<&Placement> {
    tab.model_ui
        .placement
        .as_ref()
        .filter(|p| p.revision == tab.render_revision())
}

pub fn active(tab: &Tab) -> bool {
    current(tab).is_some()
}

pub(super) fn controls(tab: &Tab, kit: &Kit) -> El {
    let id = tab.id;
    let label = if tab.camera.pitch.sin().abs() < 0.05 {
        "Orbit to see the placement plane"
    } else {
        "Pick the box base corner"
    };
    col()
        .gap(4.)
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

fn at(tab: &Tab, point: [f32; 2], size: [f32; 2]) -> Option<[f64; 3]> {
    let z = match current(tab)?.sketch.as_deref() {
        Some(id) => sketch_faces::outline(tab, id)
            .filter(|outline| outline.plane.orientation == model::WorldPlane::Xy)
            .map_or(0., |outline| outline.plane.origin[2]),
        None => 0.,
    };
    let [x, y] = Projection::current(tab, size)
        .on_plane(point, z)?
        .map(|n| (n * 100.).round() / 100.);
    Some([x, y, z])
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
    let Some([x, y, z]) = at(tab, point, size) else {
        return false;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return false;
    };
    tab.model_ui.placement = None;
    let binding = model.next_body();
    append(
        tab,
        &format!("\nconst {binding} = box({{ at: [{x},{y},{z}], size: {BOX_SIZE:?} }});\n"),
    );
    true
}

pub(super) fn paint(tab: &Tab, mut shape: Shape, projection: Projection) -> Shape {
    let Some([x, y, z]) = current(tab).and_then(|p| p.hover) else {
        return shape;
    };
    let ink = rune::Color {
        r: 0.23,
        g: 0.72,
        b: 1.,
        a: 0.95,
    };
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
    shape
}
