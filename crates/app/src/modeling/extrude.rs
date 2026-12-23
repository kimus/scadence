use std::ops::Range;
use std::sync::Arc;

use scadence_openscad::{
    Rendered,
    model::face::{self, Boundary},
};
use scadence_viewport::Mesh;

use super::*;
use crate::{
    preview::{Framing, Projection},
    tabs::RenderRevision,
};

enum Input {
    Sketch {
        id: String,
        boundary: Option<Boundary>,
    },
    Solid {
        id: String,
        face: crate::solid_mesh::NamedFace,
        mode: model::SolidExtrudeMode,
    },
}

pub struct Draft {
    base: RenderRevision,
    version: u64,
    binding: String,
    input: Input,
    anchor: [f64; 3],
    range: Range<usize>,
    prefix: String,
    suffix: String,
    field: TextEdit,
    distance: Option<f64>,
    mesh: Option<Arc<Mesh>>,
    error: Option<String>,
}

impl Draft {
    fn replacement(&self, distance: f64) -> String {
        let result = if matches!(
            self.input,
            Input::Solid {
                mode: model::SolidExtrudeMode::New,
                ..
            }
        ) {
            ", result: { mode: \"new\" }"
        } else {
            ""
        };
        format!("{}{distance}{result} }});\n{}", self.prefix, self.suffix)
    }

    fn result_id(&self) -> &str {
        match &self.input {
            Input::Solid {
                id,
                mode: model::SolidExtrudeMode::Add,
                ..
            } => id,
            _ => &self.binding,
        }
    }

    fn normal(&self) -> [f64; 3] {
        match self.input {
            Input::Sketch { .. } => [0., 0., 1.],
            Input::Solid { face, .. } => face.face.normal().map(f64::from),
        }
    }
}

pub(super) fn start(
    tab: &mut Tab,
    sketch: &str,
    boundary: Option<Boundary>,
    tx: &mut Tx,
) -> Result<(), String> {
    let source = &tab.document.edit.text;
    let model = model::read(source)?;
    let profile = model.sketch(sketch).ok_or("Sketch no longer exists")?;
    let outline =
        sketch_faces::outline(tab, sketch).ok_or("Wait for the current sketch preview")?;
    let anchor = if let Some(paths) = &boundary {
        let loops = outline
            .topology
            .as_ref()
            .ok_or("No selectable faces")?
            .resolve(paths)?;
        let [x, y, z] = outline.origin;
        center(loops.into_iter().flatten().map(|[a, b]| [x + a, y + b, z]))
            .ok_or("Select a sketch face first")?
    } else {
        if profile.single_profile().is_none() {
            return Err("Select a sketch face first".into());
        }
        center(outline.contours.iter().flatten().map(|p| p.map(f64::from)))
            .ok_or("No closed sketch outline")?
    };
    let selection = boundary.as_ref().map_or_else(
        || sketch.into(),
        |paths| face::selection_source(sketch, paths),
    );
    let binding = model.next_body();
    let site = if boundary.is_some()
        && let Some((span, keyed)) = sketch_faces::keyed_edit(profile, source, None)
    {
        // Name the drawings and insert the feature in the same undoable edit.
        let start = span.start;
        let mut keyed_source = source.clone();
        keyed_source.replace_range(span, &keyed);
        let (site, before, after) = model::read(&keyed_source)?.declaration_site(&keyed_source);
        let start = start.min(site.start);
        (
            start..source.len(),
            format!("{}{before}", &keyed_source[start..site.start]),
            format!("{after}{}", &keyed_source[site.end..]),
        )
    } else {
        model.declaration_site(source)
    };
    start_draft(
        tab,
        binding,
        selection,
        Input::Sketch {
            id: sketch.into(),
            boundary,
        },
        anchor,
        site,
        tx,
    );
    Ok(())
}

pub(super) fn start_solid(tab: &mut Tab, tx: &mut Tx) -> Result<(), String> {
    let source = &tab.document.edit.text;
    let model = model::read(source)?;
    let (target, face) =
        super::solid_selection::box_face(tab, &model).ok_or("Select one current named box face")?;
    let selection = format!("{}.face({:?})", target.binding, face.face.name());
    let site = model.declaration_site(source);
    let input = Input::Solid {
        id: target.body.id.clone(),
        face,
        mode: model::SolidExtrudeMode::Add,
    };
    start_draft(
        tab,
        model.next_body(),
        selection,
        input,
        face.center,
        site,
        tx,
    );
    Ok(())
}

fn start_draft(
    tab: &mut Tab,
    binding: String,
    selection: String,
    input: Input,
    anchor: [f64; 3],
    (range, mut prefix, suffix): (Range<usize>, String, String),
    tx: &mut Tx,
) {
    use std::fmt::Write as _;
    write!(
        prefix,
        "\nconst {binding} = extrude({selection}, {{ distance: "
    )
    .unwrap();
    cancel_tools(tab);
    tab.model_ui.error = None;
    tab.camera.framing.get_or_insert(Framing::SKETCH);
    tab.model_ui.draft_version += 1;
    let mut field = TextEdit::new("10");
    field.set_selection(0, 2);
    tab.model_ui.extrude = Some(Draft {
        base: tab.render_revision(),
        version: tab.model_ui.draft_version,
        binding,
        input,
        anchor,
        range,
        prefix,
        suffix,
        field,
        distance: Some(10.),
        mesh: None,
        error: None,
    });
    tx.focus_in("model-extrude-distance", "input", false);
}

fn set_mode(tab: &mut Tab, mode: model::SolidExtrudeMode, tx: &mut Tx) {
    if current(tab).is_none() {
        return;
    }
    let draft = tab.model_ui.extrude.as_mut().unwrap();
    let Input::Solid { mode: active, .. } = &mut draft.input else {
        return;
    };
    if *active != mode {
        *active = mode;
        tab.model_ui.draft_version += 1;
        draft.version = tab.model_ui.draft_version;
        draft.mesh = None;
        draft.error = None;
        tx.wake_after(std::time::Duration::ZERO);
    }
}

fn center(mut points: impl Iterator<Item = [f64; 3]>) -> Option<[f64; 3]> {
    let first = points.next()?;
    let (lo, hi) = points.fold((first, first), |(a, b), p| {
        (
            std::array::from_fn(|i| a[i].min(p[i])),
            std::array::from_fn(|i| b[i].max(p[i])),
        )
    });
    Some(std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5))
}

pub fn refresh(tab: &mut Tab) {
    let revision = tab.render_revision();
    let Some(draft) = &mut tab.model_ui.extrude else {
        return;
    };
    if draft.base != revision {
        tab.model_ui.extrude = None;
    }
}

fn input_distance(field: &TextEdit) -> Option<f64> {
    field
        .text
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.)
}

fn accept_distance(tab: &mut Tab) {
    refresh(tab);
    let Some(draft) = &mut tab.model_ui.extrude else {
        return;
    };
    let distance = input_distance(&draft.field);
    if draft.distance != distance {
        tab.model_ui.draft_version += 1;
        draft.version = tab.model_ui.draft_version;
        draft.distance = distance;
        draft.error = None;
        if distance.is_none() {
            draft.mesh = None;
        }
    }
}

pub fn current(tab: &Tab) -> Option<&Draft> {
    tab.model_ui
        .extrude
        .as_ref()
        .filter(|draft| draft.base == tab.render_revision())
}

pub fn preview_token(tab: &Tab) -> Option<u64> {
    let draft = current(tab)?;
    draft.distance.map(|_| draft.version)
}

pub fn candidate(tab: &Tab) -> Option<String> {
    let draft = current(tab)?;
    let mut source = tab.document.edit.text.clone();
    source.replace_range(draft.range.clone(), &draft.replacement(draft.distance?));
    Some(source)
}

pub fn publish(tab: &mut Tab, version: u64, output: Result<Rendered, String>) {
    if preview_token(tab) != Some(version) {
        return;
    }
    let draft = tab.model_ui.extrude.as_mut().unwrap();
    match output.and_then(|out| {
        if let Some(issue) = out.step_issues.get(&draft.binding) {
            return Err(issue.message.clone());
        }
        out.bodies
            .into_iter()
            .find(|(id, _)| id == draft.result_id())
            .map(|(_, mesh)| mesh)
            .ok_or_else(|| "The extrusion produces no solid".into())
    }) {
        Ok(mesh) => {
            draft.mesh = Some(Arc::new(mesh));
            draft.error = None;
        }
        Err(error) => {
            draft.mesh = None;
            draft.error = Some(error);
        }
    }
}

pub fn mesh(tab: &Tab) -> Option<&Arc<Mesh>> {
    current(tab)?.mesh.as_ref()
}

pub fn replaced_body(tab: &Tab) -> Option<&str> {
    let draft = current(tab)?;
    if draft.mesh.is_some()
        && let Input::Solid {
            id,
            mode: model::SolidExtrudeMode::Add,
            ..
        } = &draft.input
    {
        Some(id)
    } else {
        None
    }
}

pub fn commit(tab: &mut Tab) -> bool {
    accept_distance(tab);
    let Some(draft) = current(tab) else {
        return false;
    };
    let Some(distance) = draft.distance else {
        return false;
    };
    if draft.error.is_some() {
        return false;
    }
    let draft = tab.model_ui.extrude.take().unwrap();
    let text = draft.replacement(distance);
    let edit = &mut tab.document.edit;
    edit.set_selection(draft.range.start, draft.range.end);
    edit.insert_user(&text);
    tab.model_ui.history = true;
    tab.model_ui.open_features.insert(draft.binding.clone());
    tab.model_ui.inspected_extrude = Some(draft.binding);
    true
}

fn confirm(state: &mut State, id: crate::tabs::TabId, tx: &mut Tx) {
    if let Some(tab) = state.tabs.get_mut(id)
        && commit(tab)
    {
        files::sync_title(state, tx);
    }
}

pub(super) fn paint(tab: &Tab, mut shape: Shape, projection: Projection) -> Shape {
    let Some(draft) = current(tab) else {
        return shape;
    };
    let ink = rune::Color {
        r: 0.14,
        g: 0.66,
        b: 1.,
        a: 1.,
    };
    let (sketch, boundary) = match &draft.input {
        Input::Sketch { id, boundary } => (id, boundary),
        Input::Solid { face, .. } => {
            return shape.stroke(
                face.corners
                    .into_iter()
                    .chain(face.corners.first().copied())
                    .map(|p| projection.screen(p))
                    .collect::<Vec<_>>(),
                2.3,
                ink,
            );
        }
    };
    let Some(outline) = sketch_faces::outline(tab, sketch) else {
        return shape;
    };
    let ink = sketch_faces::HIGHLIGHT_INK;
    if let Some(boundary) = boundary {
        if let Some(topology) = &outline.topology
            && let Ok(paths) = topology.resolve(boundary)
        {
            let [x, y, z] = outline.origin;
            for path in paths {
                shape = shape.stroke(
                    path.iter()
                        .chain(path.first())
                        .map(|&[a, b]| projection.screen([x + a, y + b, z]))
                        .collect::<Vec<_>>(),
                    2.3,
                    ink,
                );
            }
        }
    } else {
        for path in &outline.contours {
            shape = shape.stroke(
                path.iter()
                    .chain(path.first())
                    .map(|p| projection.screen(p.map(f64::from)))
                    .collect::<Vec<_>>(),
                2.3,
                ink,
            );
        }
    }
    shape
}

pub fn overlay(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    let draft = current(tab)?;
    let id = tab.id;
    let projection = Projection::current(tab, size);
    let base = projection.screen(draft.anchor);
    let (delta, rate) = projection.screen_axis(draft.anchor, draft.normal());
    let projected_distance = move |distance: f64| distance / (1. + rate * distance).max(0.02);
    let pixels = delta[0].hypot(delta[1]);
    let movable = pixels >= 0.3;
    let direction = if movable {
        delta.map(|v| (v / pixels) as f32)
    } else {
        [0., 0.]
    };
    let offset = (pixels * projected_distance(draft.distance.unwrap_or(10.))).max(28.) as f32;
    let tip = [
        (base[0] + offset * direction[0]).clamp(16., size[0].max(34.) - 16.),
        (base[1] + offset * direction[1]).clamp(18., size[1].max(38.) - 20.),
    ];
    let ink = rune::Color {
        r: 0.18,
        g: 0.60,
        b: 1.,
        a: 1.,
    };
    let arrow = if movable {
        let [dx, dy] = direction;
        let wing = |side: f32| {
            [
                12. - dx * 5. - side * dy * 7.,
                12. - dy * 5. + side * dx * 7.,
            ]
        };
        Some(
            col()
                .pin(Some(tip[0] - 12.), Some(tip[1] - 12.), None, None)
                .size(24., 24.)
                .hit()
                .cursor(if dx.abs() > dy.abs() {
                    rune::Cursor::ResizeEw
                } else {
                    rune::Cursor::ResizeNs
                })
                .focusable(true)
                .key("model-extrude-arrow")
                .label("Drag extrusion distance")
                .child(
                    canvas(Shape::new().stroke(
                        vec![wing(-1.), [12. + dx * 3., 12. + dy * 3.], wing(1.)],
                        2.5,
                        ink,
                    ))
                    .size(24., 24.)
                    .inert(),
                )
                .on_drag(move |state: &mut State, d, tx| {
                    let Some(tab) = state.tabs.get_mut(id) else {
                        return;
                    };
                    if d.cancelled || d.escaped {
                        return;
                    }
                    if d.phase == Phase::Down {
                        accept_distance(tab);
                        d.data_xy[0] =
                            current(tab).and_then(|draft| draft.distance).unwrap_or(10.) as f32;
                    } else if let Some(draft) = &mut tab.model_ui.extrude {
                        let along = (projected_distance(f64::from(d.data_xy[0]))
                            + (f64::from(d.dx) * delta[0] + f64::from(d.dy) * delta[1])
                                / (pixels * pixels))
                            .max(0.);
                        let inverse = 1. - rate * along;
                        if inverse <= 1e-6 {
                            return;
                        }
                        let distance = (along / inverse).max(0.01);
                        let distance = (distance * 100.).round() / 100.;
                        if draft.distance != Some(distance) {
                            draft.field = TextEdit::new(format!("{distance}"));
                        }
                        accept_distance(tab);
                        tx.wake_after(std::time::Duration::ZERO);
                    }
                }),
        )
    } else {
        None
    };
    let shaft = movable.then(|| {
        canvas(Shape::new().stroke(vec![base, tip], 1.5, ink))
            .size(size[0], size[1])
            .pin(Some(0.), Some(0.), None, None)
            .inert()
    });
    let field = TextInput::new(&draft.field)
        .label("Extrusion distance in millimeters")
        .on_edit_opt(move |s: &mut State| {
            s.tabs
                .get_mut(id)?
                .model_ui
                .extrude
                .as_mut()
                .map(|d| &mut d.field)
        })
        .on_blur(move |s: &mut State, tx: &mut Tx| {
            if let Some(tab) = s.tabs.get_mut(id) {
                accept_distance(tab);
            }
            tx.wake_after(std::time::Duration::ZERO);
        })
        .on_submit(move |s: &mut State, tx: &mut Tx| confirm(s, id, tx))
        .build(kit)
        .w(86.)
        .key("model-extrude-distance");
    let solid_mode = match draft.input {
        Input::Solid { mode, .. } => Some(mode),
        _ => None,
    };
    let typed_distance = input_distance(&draft.field);
    let can_apply =
        typed_distance.is_some() && (draft.distance != typed_distance || draft.error.is_none());
    let mut controls = col()
        .gap(4.)
        .padding(6.)
        .max_w(224.)
        .radius(6.)
        .fill(kit.c.layer_01)
        .hit()
        .pin(
            Some((tip[0] + 14.).min((size[0] - 224.).max(0.))),
            Some(
                (tip[1] - 20.)
                    .min((size[1] - if solid_mode.is_some() { 132. } else { 100. }).max(0.)),
            ),
            None,
            None,
        )
        .child(
            row().gap(4.).items_center().child(field).child(
                text("mm")
                    .font(type_::BODY)
                    .color(tok::theme(true).text_secondary),
            ),
        )
        .children(solid_mode.map(|active| {
            let mut modes = row().gap(4.0);
            for (mode, key) in [
                (model::SolidExtrudeMode::Add, "model-extrude-mode-add"),
                (model::SolidExtrudeMode::New, "model-extrude-mode-new"),
            ] {
                modes = modes.child(
                    Button::new(mode.label())
                        .pressed(active == mode)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            if let Some(tab) = s.tabs.get_mut(id) {
                                set_mode(tab, mode, tx);
                            }
                        })
                        .build(kit)
                        .key(key),
                );
            }
            modes
        }))
        .child(
            row()
                .gap(4.)
                .child(
                    Button::new("Apply")
                        .disabled(!can_apply)
                        .on_press(move |s: &mut State, tx: &mut Tx| confirm(s, id, tx))
                        .build(kit)
                        .key("model-apply-extrude"),
                )
                .child(
                    Button::new("Cancel")
                        .on_press(move |s: &mut State| {
                            if let Some(tab) = s.tabs.get_mut(id) {
                                cancel_tools(tab);
                            }
                        })
                        .build(kit)
                        .key("model-cancel-extrude"),
                ),
        );
    let error = if draft.distance.is_none() {
        Some("Enter a positive distance")
    } else {
        draft.error.as_deref()
    };
    if let Some(error) = error {
        controls = controls.child(
            text(error)
                .font(type_::BODY)
                .color(tok::theme(true).text_secondary)
                .key("model-extrude-status"),
        );
    }
    Some(
        col()
            .pin(Some(0.), Some(0.), None, None)
            .size(size[0], size[1])
            .children(shaft)
            .children(arrow)
            .child(controls),
    )
}
