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
        edges: Vec<crate::solid_mesh::Segment>,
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
    fn separates(&self, distance: f64) -> bool {
        distance > 0.
            && matches!(
                self.input,
                Input::Solid {
                    mode: model::SolidExtrudeMode::New,
                    ..
                }
            )
    }

    fn replacement(&self, distance: f64) -> String {
        let result = if self.separates(distance) {
            ", result: { mode: \"new\" }"
        } else {
            ""
        };
        format!("{}{distance}{result} }});\n{}", self.prefix, self.suffix)
    }

    fn result_id(&self) -> &str {
        match &self.input {
            Input::Solid { id, .. } if !self.separates(self.distance.unwrap_or(0.)) => id,
            _ => &self.binding,
        }
    }

    fn validated_distance(&self) -> Result<f64, &'static str> {
        match self.input {
            Input::Sketch { .. } => input_distance(&self.field)
                .filter(|d| *d > 0.)
                .ok_or("Enter a positive distance"),
            Input::Solid { face, .. } => {
                let distance = input_distance(&self.field)
                    .filter(|d| *d != 0.)
                    .ok_or("Enter a nonzero distance")?;
                if distance <= -face.thickness {
                    return Err("Push must leave some thickness");
                }
                Ok(distance)
            }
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
    let (target, face, edges) = super::solid_selection::extrudable_solid_face(tab, &model)
        .ok_or("This face can’t be extruded. Select a full face of a rectangular solid or a sketch extrusion’s top or bottom cap.")?;
    let selection = format!("{}.face({:?})", target.binding, face.face.name());
    let site = model.declaration_site(source);
    let input = Input::Solid {
        id: target.body.id.clone(),
        face,
        edges,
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
        .filter(|v| v.is_finite())
}

fn accept_distance(tab: &mut Tab) {
    refresh(tab);
    let Some(draft) = &mut tab.model_ui.extrude else {
        return;
    };
    let distance = draft.validated_distance().ok();
    if draft.distance != distance {
        let changed_result = draft.separates(draft.distance.unwrap_or(0.))
            != draft.separates(distance.unwrap_or(0.));
        tab.model_ui.draft_version += 1;
        draft.version = tab.model_ui.draft_version;
        draft.distance = distance;
        draft.error = None;
        if distance.is_none() || changed_result {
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
        && !draft.separates(draft.distance.unwrap_or(0.))
        && let Input::Solid { id, .. } = &draft.input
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
        Input::Solid { edges, .. } => {
            for edge in edges {
                shape = shape.stroke(
                    edge.map(|p| projection.screen(p.map(f64::from))).to_vec(),
                    2.3,
                    ink,
                );
            }
            return shape;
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

fn grid_step(tab: &Tab) -> Option<f64> {
    (!tab.model_ui.grid_snap_disabled).then(|| crate::preview::sketch_grid_step(tab))
}

fn distance_step(tab: &Tab, kit: &Kit, draft: &Draft, increase: bool) -> El {
    let id = tab.id;
    let key = if increase { "up" } else { "down" };
    let next = input_distance(&draft.field).and_then(|distance| {
        let step = grid_step(tab).unwrap_or(1.);
        let next = if increase {
            distance + step
        } else {
            distance - step
        };
        (next.is_finite()
            && (matches!(draft.input, Input::Solid { .. }) || next > 0.)
            && next != distance)
            .then_some(next)
    });
    parameters::step_control(
        kit,
        increase,
        "extrusion distance",
        format!("model-extrude-distance-{key}"),
        next.is_none(),
        move |s: &mut State, tx: &mut Tx| {
            if let Some(tab) = s.tabs.get_mut(id)
                && let Some(next) = next
                && current(tab).is_some()
                && let Some(draft) = tab.model_ui.extrude.as_mut()
            {
                draft.field = TextEdit::new(next.to_string());
                accept_distance(tab);
                tx.wake_after(std::time::Duration::ZERO);
            }
        },
    )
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
    let can_push = matches!(draft.input, Input::Solid { .. });
    let signed_offset = pixels * projected_distance(draft.distance.unwrap_or(10.));
    let offset = if can_push {
        signed_offset
    } else {
        signed_offset.max(28.)
    } as f32;
    let tip = [
        (base[0] + offset * direction[0]).clamp(16., size[0].max(34.) - 16.),
        (base[1] + offset * direction[1]).clamp(18., size[1].max(38.) - 20.),
    ];
    let ink = rune::Color::srgb(0xd1f6ff);
    let contrast = rune::Color::srgb(0x10212c);
    let arrow = if movable {
        const HALF: f32 = 18.;
        let [dx, dy] = if offset < 0. {
            direction.map(|v| -v)
        } else {
            direction
        };
        let arrowhead = [
            [HALF + dx * 5., HALF + dy * 5.],
            [HALF - dx * 8. - dy * 8., HALF - dy * 8. + dx * 8.],
            [HALF - dx * 8. + dy * 8., HALF - dy * 8. - dx * 8.],
        ];
        let outline = arrowhead
            .into_iter()
            .chain([arrowhead[0]])
            .collect::<Vec<_>>();
        Some(
            col()
                .pin(Some(tip[0] - HALF), Some(tip[1] - HALF), None, None)
                .size(2. * HALF, 2. * HALF)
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
                    canvas(
                        Shape::new()
                            .stroke(outline, 4., contrast)
                            .fill(arrowhead.to_vec(), ink),
                    )
                    .size(2. * HALF, 2. * HALF)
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
                    } else {
                        let step = grid_step(tab).unwrap_or(0.01);
                        let Some(draft) = &mut tab.model_ui.extrude else {
                            return;
                        };
                        let along = projected_distance(f64::from(d.data_xy[0]))
                            + (f64::from(d.dx) * delta[0] + f64::from(d.dy) * delta[1])
                                / (pixels * pixels);
                        let along = if can_push { along } else { along.max(0.) };
                        let inverse = 1. - rate * along;
                        if inverse <= 1e-6 {
                            return;
                        }
                        let distance = snapping::quantize(along / inverse, step);
                        let distance = if can_push {
                            distance
                        } else {
                            distance.max(step)
                        };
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
        canvas(Shape::new().stroke(vec![base, tip], 5.5, contrast).stroke(
            vec![base, tip],
            2.5,
            ink,
        ))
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
        .leading(distance_step(tab, kit, draft, false))
        .trailing(distance_step(tab, kit, draft, true))
        .build(kit)
        .w(134.)
        .key("model-extrude-distance");
    let solid_mode = match draft.input {
        Input::Solid { mode, .. } if input_distance(&draft.field).is_none_or(|d| d >= 0.) => {
            Some(mode)
        }
        _ => None,
    };
    let max_width = if solid_mode.is_some() { 224. } else { 180. };
    let panel_x = if tip[0] + 19. + max_width <= size[0] {
        tip[0] + 19.
    } else {
        (tip[0] - 19. - max_width).max(0.)
    };
    let mut controls = col()
        .key("model-extrude-controls")
        .gap(4.)
        .padding(6.)
        .max_w(max_width)
        .radius(6.)
        .fill(kit.c.layer_01)
        .hit()
        .on_any_press(move |_: &mut State, button, p, tx| {
            if button != rune::PointerButton::Primary
                || ((0. ..=p.w).contains(&p.x) && (0. ..=p.h).contains(&p.y))
            {
                return;
            }
            tx.elements_at(p.window_x, p.window_y, move |s: &mut State, stack, tx| {
                let on_arrow = stack.iter().any(|picked| {
                    picked
                        .path()
                        .split('/')
                        .any(|key| key == "model-extrude-arrow")
                });
                if !on_arrow {
                    confirm(s, id, tx);
                }
            });
        })
        .pin(
            Some(panel_x),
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
        }));
    let error = if draft.distance.is_none() {
        draft.validated_distance().err()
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
