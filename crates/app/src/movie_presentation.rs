use std::sync::Arc;

use rune::{El, col, text};
use rune_kit_core::Kit;
use scadence_openscad::{
    Rendered, model,
    replay::{Dimension, Step},
};
use scadence_viewport::Mesh;

use crate::{
    modeling,
    preview::{self, Camera, Framing},
    tabs::Tab,
};

mod clicks;
mod treatments;
#[cfg(test)]
pub(super) use clicks::FRAMES as TOOL_CLICK_FRAMES;
pub(crate) use clicks::{Click, Tool};
pub(super) use treatments::{Selection, treatment_frames};

pub(super) fn click_frames(step: &Step) -> (usize, usize) {
    (
        clicks::before(step.operation).len() * clicks::FRAMES,
        usize::from(clicks::after(step.operation).is_some()) * (clicks::FRAMES + 16),
    )
}

#[derive(Clone, Copy)]
pub(super) struct Shot {
    yaw: f32,
    pitch: f32,
    framing: Option<Framing>,
    overview: Option<Framing>,
}

impl Shot {
    pub(super) fn capture(tab: &Tab) -> Self {
        let overview = tab
            .preview
            .latest
            .as_ref()
            .map(|(_, mesh)| preview::bounds(mesh));
        Self {
            yaw: tab.camera.yaw,
            pitch: tab.camera.pitch,
            framing: tab.camera.framing,
            overview,
        }
    }

    fn frame(self, tab: &mut Tab, target: Framing, progress: f64) {
        let Some(from) = self.framing else {
            tab.camera.framing = Some(target);
            return;
        };
        let amount = smooth(progress.clamp(0., 1.));
        tab.camera.framing = Some(Framing {
            center: std::array::from_fn(|i| {
                from.center[i] + (target.center[i] - from.center[i]) * amount
            }),
            radius: from.radius * (target.radius / from.radius).powf(amount),
        });
    }
}

#[derive(Default)]
pub(super) struct Visual {
    pub strokes: Vec<Vec<[f32; 3]>>,
    pub dots: Vec<[f32; 3]>,
    pub highlights: Vec<Vec<[f32; 3]>>,
    edge_count: Option<(usize, usize)>,
    pub focus: bool,
    pub sketch_stage: Option<String>,
    pub click: Option<Click>,
    pub meshes: Vec<Arc<Mesh>>,
    pub ghost: Option<String>,
    pub reveal: Option<String>,
    label: Option<&'static str>,
}

pub(super) fn label(tab: &Tab, kit: &Kit) -> Option<El> {
    let label = tab.movie_visual.label?;
    let caption = tab.movie_visual.edge_count.map_or_else(
        || label.to_owned(),
        |(selected, total)| format!("{label} · Select edges ({selected}/{total})"),
    );
    Some(
        col()
            .key("movie-operation")
            .pin(Some(0.), Some(12.), Some(0.), None)
            .items_center()
            .inert()
            .child(
                text(caption)
                    .padding(8.)
                    .radius(6.)
                    .fill(kit.c.layer_01)
                    .color(kit.c.text_base),
            ),
    )
}

pub(super) fn focus_step(model: &model::Model, step: &Step) -> bool {
    let binding = match model
        .by_binding(&step.outputs[0])
        .map(|feature| &feature.geometry)
    {
        Some(model::Geometry::Extrude { sketch, .. }) => sketch,
        _ => &step.outputs[0],
    };
    model.sketch(binding).is_some_and(|sketch| {
        sketch.attachment.is_none()
            && matches!(sketch.drawings.as_slice(), [model::Drawing::Slot { .. }])
    })
}

pub(super) fn present(
    tab: &mut Tab,
    model: &model::Model,
    step: &Step,
    next: &Rendered,
    camera_before: Shot,
    selection: &Selection,
    (frame, duration): (usize, usize),
) {
    if step.operation == "Sketch" {
        show_sketch(tab, model, step, next, camera_before, frame);
        return;
    }
    tab.movie_visual.focus = focus_step(model, step);
    let (lead, tail) = click_frames(step);
    let motion = duration - lead - tail;
    let progress = (frame.saturating_sub(lead) as f64 / (motion - 1) as f64).min(1.);
    let view_progress = frame as f64 / (lead as f64 + (motion - 1) as f64 * 0.3);
    let Camera { yaw, pitch, .. } = Camera::default();
    let ease = smooth(view_progress.min(1.)) as f32;
    tab.camera.yaw = camera_before.yaw + (yaw - camera_before.yaw) * ease;
    tab.camera.pitch = camera_before.pitch + (pitch - camera_before.pitch) * ease;
    if step.operation != "Extrude"
        && let Some(overview) = camera_before.overview
    {
        camera_before.frame(tab, overview, view_progress);
    }
    if frame < lead {
        let tool = clicks::before(step.operation)[frame / clicks::FRAMES];
        let mut click = Click::new(tool, frame % clicks::FRAMES);
        if tool == Tool::Cutter
            && let Some(model::Geometry::Boolean { cutter, .. }) = model
                .by_binding(&step.outputs[0])
                .map(|feature| &feature.geometry)
        {
            click.label = model
                .by_binding(cutter)
                .map(|feature| feature.body.name.clone());
            tab.movie_visual.ghost = model
                .by_binding(cutter)
                .map(|feature| feature.body.id.clone());
        }
        if tool == Tool::Extrude {
            tab.movie_visual.reveal = step.inputs.first().cloned();
        }
        tab.movie_visual.click = Some(click);
        return;
    }
    if frame >= lead + motion
        && let Some(tool) = clicks::after(step.operation)
    {
        selection.show(tab, 1.);
        let after = frame - lead - motion;
        if after < clicks::FRAMES {
            tab.movie_visual.click = Some(Click::new(tool, after));
        } else if let Some(feature) = model.by_binding(&step.outputs[0])
            && let Some(target) = step.inputs.first().and_then(|id| model.by_binding(id))
        {
            modeling::edge_treatment::replay_tool(tab, feature, target);
        }
        return;
    }
    if progress < 0.3 {
        if tab.movie_visual.focus && step.operation == "Extrude" {
            tab.movie_visual.reveal = step.inputs.first().cloned();
        }
        return;
    }
    let animation = ((progress - 0.3) / 0.49).clamp(0.02, 1.);
    tab.movie_visual.label = Some(step.operation);
    selection.show(tab, animation);
    let Some(feature) = model.by_binding(&step.outputs[0]) else {
        return;
    };
    match &feature.geometry {
        model::Geometry::Extrude { sketch, face, .. } => show_extrusion(
            tab,
            step,
            next,
            &feature.body.id,
            sketch,
            face.as_ref().map(|(_, boundary)| boundary.clone()),
            animation,
        ),
        model::Geometry::Pattern { seed, axes } => {
            if let Some(seed_feature) = model.by_binding(seed) {
                show_pattern(tab, step, seed, &seed_feature.body.id, axes, animation);
            }
        }
        model::Geometry::Boolean { cutter, .. } => {
            tab.movie_visual.ghost = model
                .by_binding(cutter)
                .map(|feature| feature.body.id.clone());
        }
        _ => {}
    }
}

fn drawing_frames(drawing: &model::Drawing) -> usize {
    match drawing {
        model::Drawing::Line { .. } => 30,
        model::Drawing::Circle { .. } | model::Drawing::Arc { .. } => 48,
        model::Drawing::Rectangle { .. } | model::Drawing::Slot { .. } => 96,
    }
}

fn drawing_tool(drawing: &model::Drawing) -> Tool {
    match drawing {
        model::Drawing::Line { .. } => Tool::Line,
        model::Drawing::Rectangle { .. } => Tool::Rectangle,
        model::Drawing::Slot { .. } => Tool::Slot,
        model::Drawing::Circle { .. } => Tool::Circle,
        model::Drawing::Arc { .. } => Tool::Arc,
    }
}

pub(super) fn sketch_frames(sketch: &model::Sketch) -> usize {
    let mut previous = None;
    let drawing_frames = sketch
        .drawings
        .iter()
        .map(|drawing| {
            let tool = drawing_tool(drawing);
            let switch = previous.replace(tool) != Some(tool);
            drawing_frames(drawing) + usize::from(switch) * clicks::FRAMES
        })
        .sum::<usize>();
    clicks::FRAMES + drawing_frames.max(12)
}

fn show_sketch(
    tab: &mut Tab,
    model: &model::Model,
    step: &Step,
    next: &Rendered,
    before: Shot,
    frame: usize,
) {
    if frame < clicks::FRAMES {
        tab.movie_visual.click = Some(Click::new(Tool::Sketch, frame));
        return;
    }
    tab.movie_visual.focus = focus_step(model, step);
    let Some(sketch) = model.sketch(&step.outputs[0]) else {
        return;
    };
    let Some(outline) = next
        .outline
        .iter()
        .find(|outline| outline.id == sketch.item.id)
    else {
        return;
    };
    let mesh = Mesh {
        positions: outline
            .contours
            .iter()
            .chain(&outline.open_lines)
            .flatten()
            .copied()
            .collect(),
        ..Mesh::default()
    };
    if !mesh.positions.is_empty() {
        let mut close_up = preview::bounds(&mesh);
        close_up.radius = (close_up.radius * 1.25).max(0.5);
        before.frame(
            tab,
            close_up,
            (frame - clicks::FRAMES) as f64 / clicks::FRAMES as f64,
        );
    }
    preview::face_plane(tab, true, true, outline.plane);

    // Evaluation keeps open and closed paths separately; consume them in authored drawing order.
    let mut open = outline.open_lines.iter();
    let mut closed = outline.contours.iter();
    let mut frame = frame - clicks::FRAMES;
    let mut previous = None;
    for (drawing, key) in sketch.drawings.iter().zip(&sketch.keys) {
        let line = matches!(drawing, model::Drawing::Line { .. });
        let is_open = line || matches!(drawing, model::Drawing::Arc { .. });
        let Some(points) = (if is_open { open.next() } else { closed.next() }) else {
            return;
        };
        let mut path = points.clone();
        if !is_open {
            path.extend(points.first().copied());
        }
        let tool = drawing_tool(drawing);
        let switch = previous.replace(tool) != Some(tool);
        let lead = usize::from(switch) * clicks::FRAMES;
        let duration = drawing_frames(drawing);
        if frame >= lead + duration {
            if let Some((a, b)) = points.first().zip(points.last()).filter(|_| line) {
                tab.movie_visual.dots.extend([*a, *b]);
            }
            tab.movie_visual.strokes.push(path);
            frame -= lead + duration;
            continue;
        }
        if frame < lead {
            modeling::workspace::replay_sketch(
                tab,
                outline.plane,
                None,
                None,
                None,
                Default::default(),
            );
            tab.movie_visual.click = Some(Click::new(tool, frame));
            break;
        }
        let progress = (frame - lead) as f64 / (duration - 1) as f64;
        let get = |field| drawing_dimension(step, key, field);
        match drawing {
            model::Drawing::Line { .. } => show_line(tab, outline.plane, drawing, &path, progress),
            model::Drawing::Circle { .. } | model::Drawing::Arc { .. } => {
                modeling::workspace::replay_sketch(
                    tab,
                    outline.plane,
                    Some(drawing),
                    None,
                    None,
                    Default::default(),
                );
                let count = 1 + (path.len().saturating_sub(1) as f64 * progress) as usize;
                tab.movie_visual
                    .strokes
                    .push(path.into_iter().take(count).collect());
            }
            model::Drawing::Rectangle { .. } => {
                if let (Some(x), Some(y), Some(width), Some(height)) =
                    (get("X"), get("Y"), get("Width"), get("Height"))
                {
                    show_rectangle(
                        tab,
                        outline.plane,
                        drawing,
                        &path,
                        [x.value, y.value],
                        ([width, height], get("Radius")),
                        progress,
                    );
                }
            }
            model::Drawing::Slot { .. } => {
                if let (Some(x), Some(y), Some(width), Some(length), Some(angle)) = (
                    get("X"),
                    get("Y"),
                    get("Width"),
                    get("Length"),
                    get("Angle"),
                ) {
                    show_slot(
                        tab,
                        outline.plane,
                        drawing,
                        [x.value, y.value],
                        [width, length, angle],
                        &path,
                        progress,
                    );
                }
            }
        }
        break;
    }
}

fn show_line(
    tab: &mut Tab,
    plane: model::SketchPlane,
    drawing: &model::Drawing,
    path: &[[f32; 3]],
    progress: f64,
) {
    let Some((&start, &end)) = path.first().zip(path.last()) else {
        return;
    };
    tab.movie_visual.dots.push(start);
    let sweep = ((progress - 0.22) / 0.52).clamp(0., 1.) as f32;
    if sweep > 0. {
        let tip = std::array::from_fn(|i| start[i] + (end[i] - start[i]) * sweep);
        tab.movie_visual.strokes.push(vec![start, tip]);
        tab.movie_visual.dots.push(tip);
    }
    let position = (progress >= 0.22).then(|| plane.local(start.map(f64::from)));
    modeling::workspace::replay_sketch(
        tab,
        plane,
        Some(drawing),
        position,
        None,
        Default::default(),
    );
}

fn show_rectangle(
    tab: &mut Tab,
    plane: model::SketchPlane,
    drawing: &model::Drawing,
    path: &[[f32; 3]],
    at: [f64; 2],
    (dimensions, radius): ([&Dimension; 2], Option<&Dimension>),
    progress: f64,
) {
    let model::Drawing::Rectangle { direction, .. } = drawing else {
        return;
    };
    let half: [f64; 2] =
        std::array::from_fn(|i| dimensions[i].value * f64::from(direction[i]) * 0.5);
    let center = [at[0] + half[0], at[1] + half[1]];
    tab.movie_visual
        .dots
        .push(plane.world(center).map(|p| p as f32));
    let scales = [0.63, 0.79].map(|end| ((progress - 0.18) / (end - 0.18)).clamp(0., 1.));
    if progress > 0.18 {
        if let Some(radius) = radius.filter(|r| r.value > 0. && progress >= 0.86) {
            tab.movie_visual.sketch_stage = Some(format!(
                "Rectangle · Saved corner radius: {} mm",
                radius.value
            ));
            tab.movie_visual.strokes.push(path.to_vec());
        } else {
            let world = |u: f64, v: f64| {
                plane
                    .world([
                        center[0] + u * half[0] * scales[0],
                        center[1] + v * half[1] * scales[1],
                    ])
                    .map(|p| p as f32)
            };
            let corner = world(1., 1.);
            tab.movie_visual.dots.push(corner);
            tab.movie_visual.strokes.push(vec![
                corner,
                world(-1., 1.),
                world(-1., -1.),
                world(1., -1.),
                corner,
            ]);
        }
    }
    let values = std::array::from_fn(|i| {
        if scales[i] > 0. {
            dimension(dimensions[i], scales[i])
        } else {
            String::new()
        }
    });
    modeling::workspace::replay_sketch(
        tab,
        plane,
        Some(drawing),
        (progress >= 0.18).then_some(center),
        None,
        values,
    );
}

fn show_slot(
    tab: &mut Tab,
    plane: model::SketchPlane,
    drawing: &model::Drawing,
    center: [f64; 2],
    [width, length, angle]: [&Dimension; 3],
    outline: &[[f32; 3]],
    progress: f64,
) {
    let [u, v] = [
        angle.value.to_radians().cos(),
        angle.value.to_radians().sin(),
    ];
    let world = |along: f64, across: f64| {
        plane
            .world([
                center[0] + along * u - across * v,
                center[1] + along * v + across * u,
            ])
            .map(|p| p as f32)
    };
    const CENTER: f64 = 0.15;
    const DIRECTION: f64 = 0.30;
    const WIDTH: f64 = 0.50;
    const LENGTH: f64 = 0.68;
    const READY: f64 = 0.86;
    let stage = if progress < DIRECTION {
        "Slot · Set center"
    } else if progress < WIDTH {
        "Slot · Set direction"
    } else if progress < LENGTH {
        "Slot · Set width"
    } else if progress < READY {
        "Slot · Set length"
    } else {
        "Slot · Confirm dimensions"
    };
    tab.movie_visual.sketch_stage = Some(stage.into());
    let half = ((length.value - width.value) * 0.5).max(0.);
    let across = ((progress - WIDTH) / (LENGTH - WIDTH)).clamp(0., 1.);
    let extend = ((progress - LENGTH) / (READY - LENGTH)).clamp(0., 1.);
    let shown_half = half * (0.72 + 0.28 * extend);
    if (CENTER..READY).contains(&progress) {
        tab.movie_visual.dots.push(world(0., 0.));
    }
    if (DIRECTION..WIDTH).contains(&progress) {
        let end = half * 0.72 * ((progress - DIRECTION) / (WIDTH - DIRECTION));
        let tip = world(end, 0.);
        tab.movie_visual.strokes.push(vec![world(0., 0.), tip]);
        tab.movie_visual.dots.push(tip);
    }
    if progress >= READY {
        tab.movie_visual.strokes.push(outline.to_vec());
    } else if across > 0. {
        let radius = width.value * 0.5 * across;
        let mut stroke = Vec::new();
        for sign in [1., -1.] {
            for i in 0..=16 {
                let a = std::f64::consts::PI * (f64::from(i) / 16. - 0.5);
                stroke.push(world(
                    sign * (shown_half + radius * a.cos()),
                    sign * radius * a.sin(),
                ));
            }
        }
        stroke.push(stroke[0]);
        tab.movie_visual.strokes.push(stroke);
    }
    let axis =
        (progress >= WIDTH).then(|| [u * (half * 0.72).max(0.001), v * (half * 0.72).max(0.001)]);
    let width_text = if across > 0. {
        dimension(width, across)
    } else {
        String::new()
    };
    let length_text = if progress >= READY {
        length.expression.clone()
    } else if across > 0. {
        format!("{:.1}", 2. * shown_half + width.value * across)
    } else {
        String::new()
    };
    modeling::workspace::replay_sketch(
        tab,
        plane,
        Some(drawing),
        (progress >= CENTER).then_some(center),
        axis,
        [width_text, length_text],
    );
}

fn drawing_dimension<'a>(step: &'a Step, key: &str, field: &str) -> Option<&'a Dimension> {
    let label = format!("{key} {field}");
    step.dimensions
        .as_ref()
        .ok()?
        .iter()
        .find(|d| d.label == label)
}

fn dimension(dimension: &Dimension, progress: f64) -> String {
    if progress >= 1. {
        dimension.expression.clone()
    } else {
        let value = dimension.value * progress;
        format!("{:.1}", (value * 10.).round() / 10.)
    }
}

fn show_extrusion(
    tab: &mut Tab,
    step: &Step,
    next: &Rendered,
    body: &str,
    sketch: &str,
    boundary: Option<model::face::Boundary>,
    progress: f64,
) {
    let Some(distance) = step.dimensions.as_ref().ok().and_then(|d| d.first()) else {
        return;
    };
    let Some(outline) = tab
        .preview
        .outline
        .iter()
        .find(|outline| outline.id == sketch)
    else {
        return;
    };
    let plane = outline.plane;
    let points = outline.contours.iter().flatten();
    let (sum, count) = points.fold(([0.; 3], 0), |(sum, n), point| {
        (std::array::from_fn(|i| sum[i] + f64::from(point[i])), n + 1)
    });
    let anchor = if count > 0 {
        sum.map(|v| v / f64::from(count))
    } else {
        plane.origin
    };
    let normal = plane.normal();
    modeling::extrude::replay_sketch(
        tab,
        sketch,
        boundary,
        anchor,
        normal,
        distance.value * progress,
        &dimension(distance, progress),
    );
    if let Some((_, mesh)) = next.bodies.iter().find(|(id, _)| id == body) {
        let mut mesh = mesh.clone();
        for point in &mut mesh.positions {
            let height = (0..3)
                .map(|i| (f64::from(point[i]) - plane.origin[i]) * normal[i])
                .sum::<f64>();
            for i in 0..3 {
                point[i] += (height * (progress - 1.) * normal[i]) as f32;
            }
        }
        tab.movie_visual.meshes.push(Arc::new(mesh));
    }
}

fn show_pattern(
    tab: &mut Tab,
    step: &Step,
    seed: &str,
    body: &str,
    axes: &[Option<model::PatternAxis>; 3],
    progress: f64,
) {
    let Ok(dimensions) = &step.dimensions else {
        return;
    };
    let mut dimensions = dimensions.iter();
    let mut count = [1; 3];
    let mut spacing = [0.; 3];
    let fields = std::array::from_fn(|i| {
        let Some(axis) = &axes[i] else {
            return ["1".into(), "10".into()];
        };
        let (Some(n), Some(d)) = (dimensions.next(), dimensions.next()) else {
            return ["1".into(), "10".into()];
        };
        count[i] = n.value as usize;
        spacing[i] = if axis.total && count[i] > 1 {
            d.value / (count[i] - 1) as f64
        } else {
            d.value
        };
        [
            n.expression.clone(),
            if axis.total {
                spacing[i].to_string()
            } else {
                d.expression.clone()
            },
        ]
    });
    modeling::linear_pattern::replay_tool(tab, seed, fields);
    tab.movie_visual.reveal = Some(body.to_owned());
    let Some((_, mesh)) = tab.preview.bodies.iter().find(|(id, _)| id == body) else {
        return;
    };
    let number =
        ((count.iter().product::<usize>().saturating_sub(1)) as f64 * progress).round() as usize;
    let mut copies = Mesh::default();
    for index in 1..=number {
        let shift = [
            index % count[0],
            index / count[0] % count[1],
            index / (count[0] * count[1]),
        ];
        let offset: [f32; 3] = std::array::from_fn(|i| (spacing[i] * shift[i] as f64) as f32);
        let base = copies.positions.len() as u32;
        copies.positions.extend(
            mesh.positions
                .iter()
                .map(|p| std::array::from_fn(|i| p[i] + offset[i])),
        );
        copies.normals.extend_from_slice(&mesh.normals);
        copies.indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    if !copies.is_empty() {
        tab.movie_visual.meshes.push(Arc::new(copies));
    }
}

fn smooth(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}
