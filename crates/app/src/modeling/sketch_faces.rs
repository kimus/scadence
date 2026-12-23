use super::*;
use scadence_openscad::{SketchOutline, model::face};

pub(super) struct Pick {
    sketch: String,
    replace: Option<String>,
    revision: crate::document::Revision,
    chosen: BTreeSet<usize>,
    hover: Option<usize>,
}

pub(super) fn outline<'a>(tab: &'a Tab, id: &str) -> Option<&'a SketchOutline> {
    (tab.preview.sketch_revision == Some(tab.render_revision())).then_some(())?;
    tab.preview.outline.iter().find(|outline| outline.id == id)
}

pub(super) fn cancel(tab: &mut Tab) -> bool {
    tab.model_ui.pick.take().is_some()
}

pub(super) fn begin(tab: &mut Tab, sketch: &str, replace: Option<String>) {
    super::cancel_tools(tab);
    tab.model_ui.error = None;
    if let Some(outline) = outline(tab, sketch)
        && outline.topology.is_none()
    {
        tab.model_ui.error = outline.topology_error.clone();
        return;
    }
    tab.model_ui.pick = Some(Pick {
        sketch: sketch.into(),
        replace,
        revision: tab.document.revision(),
        chosen: BTreeSet::new(),
        hover: None,
    });
}

pub(super) fn controls(tab: &Tab, kit: &Kit, sketch: Option<&model::Sketch>) -> Option<El> {
    let id = tab.id;
    if let Some(pick) = &tab.model_ui.pick {
        let n = if pick.revision == tab.document.revision() {
            pick.chosen.len()
        } else {
            0
        };
        let replace = pick.replace.is_some();
        return Some(
            col()
                .gap(4.)
                .children((tab.camera.pitch.sin().abs() < 0.05).then(|| {
                    text("Orbit to see the sketch plane")
                        .font(type_::BODY)
                        .color(tok::theme(true).text_secondary)
                }))
                .child(
                    action(
                        if replace {
                            "Apply Face Selection".into()
                        } else {
                            format!("Extrude ({n})")
                        },
                        Glyph::Extrude,
                    )
                    .disabled(n == 0)
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(id)
                            && apply_pick(tab, tx)
                        {
                            files::sync_title(state, tx);
                        }
                    })
                    .build(kit, "model-commit-faces"),
                )
                .child(
                    action("Deselect All", Glyph::Cancel)
                        .on_press(move |state: &mut State| {
                            if let Some(tab) = state.tabs.get_mut(id) {
                                cancel(tab);
                            }
                        })
                        .build(kit, "model-cancel-faces"),
                ),
        );
    }
    let sketch = sketch?;
    let name = sketch.item.id.clone();
    let pick_name = name.clone();
    Some(
        col()
            .gap(4.)
            .child(
                action("Draw Line", Glyph::Line)
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            super::placement::start(
                                tab,
                                super::placement::Tool::Line(name.clone()),
                                tx,
                            );
                        }
                    })
                    .build(kit, "model-sketch-line"),
            )
            .child(
                action("Select Faces", Glyph::Face)
                    .on_press(move |state: &mut State, tx: &mut Tx| {
                        if let Some(tab) = state.tabs.get_mut(id) {
                            begin(tab, &pick_name, None);
                            tx.focus("preview-surface", false);
                        }
                    })
                    .build(kit, "model-pick-faces"),
            ),
    )
}

pub(super) fn keyed_edit(
    sketch: &model::Sketch,
    source: &str,
    extra: Option<&str>,
) -> Option<(std::ops::Range<usize>, String)> {
    let end = sketch.drawing_spans.last().unwrap().end;
    match &sketch.container {
        Some((_, true)) => extra.map(|text| (end..end, text.into())),
        Some((span, false)) => {
            let mut value = source[span.clone()].to_owned();
            // Insert after the last drawing, before any trailing comma or comment.
            if let Some(text) = extra {
                value.insert_str(end - span.start, text);
            }
            for (key, drawing) in sketch.keys.iter().zip(&sketch.drawing_spans).rev() {
                value.insert_str(drawing.start - span.start, &format!("{key}: "));
            }
            value.replace_range(..1, "{");
            value.pop();
            value.push('}');
            Some((span.clone(), value))
        }
        None => {
            let drawing = sketch.drawing_spans[0].clone();
            let original = &source[drawing.clone()];
            Some((
                drawing,
                format!(
                    "sketch({{ drawings: {{ drawing_1: {original}{} }} }})",
                    extra.unwrap_or("")
                ),
            ))
        }
    }
}

fn apply_pick(tab: &mut Tab, tx: &mut Tx) -> bool {
    let Some(pick) = tab.model_ui.pick.take() else {
        return false;
    };
    if pick.revision != tab.document.revision() {
        return false;
    }
    let result = (|| {
        let topology = outline(tab, &pick.sketch)
            .and_then(|o| o.topology.as_ref())
            .ok_or("Sketch preview is not current")?;
        let boundary = topology.boundary(&pick.chosen)?;
        if let Some(binding) = pick.replace {
            let model = model::read(&tab.document.edit.text)?;
            let Some(model::Geometry::Extrude {
                face: Some((span, _)),
                ..
            }) = model.by_binding(&binding).map(|feature| &feature.geometry)
            else {
                return Err("Extrude no longer exists".into());
            };
            let text = face::selection_source(&pick.sketch, &boundary);
            let edit = &mut tab.document.edit;
            edit.set_selection(span.start, span.end);
            edit.insert_user(&text);
            tab.model_ui.inspected_extrude = Some(binding);
            Ok(true)
        } else {
            super::extrude::start(tab, &pick.sketch, Some(boundary), tx)?;
            Ok(false)
        }
    })();
    match result {
        Ok(committed) => committed,
        Err(error) => {
            tab.model_ui.error = Some(error);
            false
        }
    }
}

fn hit(tab: &Tab, point: [f32; 2], size: [f32; 2]) -> Option<usize> {
    let pick = tab.model_ui.pick.as_ref()?;
    let outline = outline(tab, &pick.sketch)?;
    let [x, y, z] = outline.origin;
    let [u, v] = crate::preview::Projection::current(tab, size).on_plane(point, z)?;
    outline.topology.as_ref()?.face_at([u - x, v - y])
}

pub fn hover(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) {
    let index = hit(tab, point, size);
    if let Some(pick) = &mut tab.model_ui.pick {
        pick.hover = index;
    }
}

pub fn clear_hover(tab: &mut Tab) {
    if let Some(pick) = &mut tab.model_ui.pick {
        pick.hover = None;
    }
}

pub fn click(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) {
    if let Some(i) = hit(tab, point, size)
        && let Some(pick) = &mut tab.model_ui.pick
    {
        let revision = tab.document.revision();
        if pick.revision != revision {
            pick.revision = revision;
            pick.chosen.clear();
        }
        if !pick.chosen.remove(&i) {
            pick.chosen.insert(i);
        }
    }
}

pub fn is_picking(tab: &Tab) -> bool {
    tab.model_ui.pick.is_some()
}
pub(super) fn add_line(tab: &mut Tab, id: &str, from: &str, to: &str) -> bool {
    let edit = &mut tab.document.edit;
    let Ok(model) = model::read(&edit.text) else {
        return false;
    };
    let Some(sketch) = model.sketch(id) else {
        return false;
    };
    let key = (1..)
        .map(|n| format!("line_{n}"))
        .find(|key| !sketch.keys.contains(key) && !edit.text.contains(&format!("\\\"{key}.")))
        .unwrap();
    let line = format!(", {key}: line({{ from: {from}, to: {to} }})");
    let (range, replacement) =
        keyed_edit(sketch, &edit.text, Some(&line)).expect("appending a drawing edits source");
    edit.set_selection(range.start, range.end);
    edit.insert_user(&replacement);
    true
}

pub(super) const INK: rune::Color = rune::Color {
    r: 0.025,
    g: 0.11,
    b: 0.70,
    a: 1.0,
};

pub(super) const HIGHLIGHT_INK: rune::Color = rune::Color {
    r: 0.92,
    g: 0.43,
    b: 0.025,
    a: 1.0,
};

pub fn fill_level(tab: &Tab, sketch: &str, face: usize) -> Option<u32> {
    if tab.model_ui.hidden_sketches.contains(sketch) {
        return None;
    }
    match tab
        .model_ui
        .pick
        .as_ref()
        .filter(|pick| pick.sketch == sketch && pick.revision == tab.document.revision())
    {
        Some(pick) if pick.chosen.contains(&face) => Some(2),
        Some(pick) if pick.hover == Some(face) => Some(1),
        Some(_) => Some(0),
        None if tab.model_ui.is_selected(sketch) => Some(2),
        None => Some(solid_selection::region_level(tab, sketch, face)),
    }
}

pub(super) fn paint(tab: &Tab, mut shape: Shape, project: impl Fn([f32; 3]) -> [f32; 2]) -> Shape {
    if let Some(pick) = &tab.model_ui.pick {
        if pick.revision == tab.document.revision()
            && let Some(outline) = outline(tab, &pick.sketch)
            && !tab.model_ui.hidden_sketches.contains(&pick.sketch)
            && let Some(topology) = &outline.topology
        {
            for (i, paths) in topology.faces().into_iter().enumerate() {
                if pick.chosen.contains(&i) || pick.hover == Some(i) {
                    shape = stroke_faces(shape, paths, outline.origin, &project, HIGHLIGHT_INK);
                }
            }
        }
        return shape;
    }
    for outline in &tab.preview.outline {
        if tab.model_ui.hidden_sketches.contains(&outline.id) {
            continue;
        }
        if let Some(topology) = &outline.topology {
            for index in solid_selection::outlined_regions(tab, &outline.id) {
                if let Some(paths) = topology.face_paths(index) {
                    shape = stroke_faces(shape, paths, outline.origin, &project, HIGHLIGHT_INK);
                }
            }
        }
    }
    if let Some(binding) = &tab.model_ui.inspected_extrude
        && let Ok(model) = model::read(&tab.document.edit.text)
        && let Some(model::Geometry::Extrude {
            sketch,
            face: Some((_, boundary)),
            ..
        }) = model.by_binding(binding).map(|f| &f.geometry)
        && let Some(outline) = outline(tab, sketch)
        && let Some(topology) = &outline.topology
        && let Ok(paths) = topology.resolve(boundary)
    {
        shape = stroke_faces(shape, paths, outline.origin, &project, HIGHLIGHT_INK);
    }
    shape
}

fn stroke_faces(
    mut shape: Shape,
    paths: Vec<Vec<face::Point>>,
    [x, y, z]: [f64; 3],
    project: &impl Fn([f32; 3]) -> [f32; 2],
    ink: rune::Color,
) -> Shape {
    for path in paths {
        let points = path
            .iter()
            .chain(path.first())
            .map(|&[a, b]| project([(x + a) as f32, (y + b) as f32, z as f32]))
            .collect::<Vec<_>>();
        shape = shape.stroke(points, 2.5, ink);
    }
    shape
}
