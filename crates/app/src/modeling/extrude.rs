use std::ops::Range;
use std::sync::Arc;

use scadence_openscad::{
    Overlap, Rendered,
    model::face::{self, Boundary},
};

use super::*;
use crate::{
    preview::{Framing, Projection},
    render::DraftMesh,
    solid_mesh::Geometry,
    tabs::RenderRevision,
};

enum Input {
    Sketch {
        id: String,
        binding: String,
        selection: String,
        boundary: Option<Boundary>,
        anchor: [f64; 3],
        normal: [f64; 3],
    },
    Solid {
        id: String,
        target: String,
        moving: bool,
        moving_axis: Option<usize>,
        attachments: Vec<AttachmentTransfer>,
        faces: Vec<solid_selection::ExtrudableFace>,
        steps: Vec<String>,
        result_binding: String,
    },
}

struct AttachmentTransfer {
    face: model::BoxFace,
    before: Range<usize>,
    declaration: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultMode {
    Separate,
    Union,
    Intersect,
    Subtract,
}

impl ResultMode {
    const ALL: [Self; 4] = [Self::Separate, Self::Union, Self::Intersect, Self::Subtract];

    fn operation(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Separate => None,
            Self::Union => Some(("union", "")),
            Self::Intersect => Some(("intersect", ", { keepCutter: false }")),
            Self::Subtract => Some(("subtract", "")),
        }
    }
}

pub struct Draft {
    base: RenderRevision,
    version: u64,
    input: Input,
    range: Range<usize>,
    prefix: String,
    suffix: String,
    field: TextEdit,
    distance: Option<f64>,
    preview: Option<PreviewMesh>,
    error: Option<String>,
    overlaps: Option<Vec<Overlap>>,
    choice: Option<(String, ResultMode)>,
    pending_confirmation: bool,
}

struct PreviewMesh {
    version: u64,
    mesh: DraftMesh,
    solidcraft: Option<crate::solidcraft::PreviewEngine>,
    replaced_neighbor: Option<String>,
    walls: Vec<model::SketchWall>,
    slots: Vec<model::MoveSlot>,
}

impl Draft {
    fn preview_ready(&self) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|preview| preview.version == self.version)
    }

    fn solid(&self) -> bool {
        matches!(self.input, Input::Solid { .. })
    }

    fn moving(&self) -> bool {
        matches!(self.input, Input::Solid { moving: true, .. })
    }

    fn result(&self) -> Option<(&Overlap, ResultMode)> {
        let [neighbor] = self.overlaps.as_deref()? else {
            return None;
        };
        let mode = self
            .choice
            .as_ref()
            .filter(|(id, _)| id == &neighbor.id)
            .map_or(ResultMode::Union, |(_, mode)| *mode);
        Some((neighbor, mode))
    }

    fn replacement(&self, distance: f64) -> String {
        use std::fmt::Write as _;
        let mut declarations = self.prefix.clone();
        match &self.input {
            Input::Sketch {
                binding, selection, ..
            } => {
                writeln!(
                    declarations,
                    "\nconst {binding} = extrude({selection}, {{ distance: {distance} }});"
                )
                .unwrap();
            }
            Input::Solid {
                target,
                faces,
                steps,
                moving: true,
                attachments,
                ..
            } => {
                let follows = |attachment: &AttachmentTransfer| {
                    let handle = model::MoveHandle::Face(attachment.face).source();
                    faces.iter().any(|face| face.reference == handle)
                };
                for attachment in attachments.iter().rev().filter(|a| follows(a)) {
                    declarations.replace_range(attachment.before.clone(), "");
                }
                let handles = faces
                    .iter()
                    .map(|face| face.reference.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(declarations, "\nconst {} = moveFace({target}, {{ faces: [{handles}], distance: {distance} }});", steps[0]).unwrap();
                for attachment in attachments.iter().filter(|a| follows(a)) {
                    writeln!(
                        declarations,
                        "{};",
                        attachment.declaration.trim_end_matches(';')
                    )
                    .unwrap();
                }
            }
            Input::Solid {
                target,
                faces,
                steps,
                ..
            } => {
                let mut target = target.as_str();
                // Caps can produce another supported prism; a wall step may not expose named caps.
                let is_wall =
                    |face: &&solid_selection::ExtrudableFace| face.reference.starts_with("wall(");
                let ordered = faces
                    .iter()
                    .filter(|face| !is_wall(face))
                    .chain(faces.iter().filter(is_wall));
                for (face, binding) in ordered.zip(steps) {
                    writeln!(
                        declarations,
                        "\nconst {binding} = extrude({target}.{}, {{ distance: {distance} }});",
                        face.reference
                    )
                    .unwrap();
                    target = binding;
                }
            }
        }
        if let (Input::Solid { result_binding, .. }, Some((neighbor, mode))) =
            (&self.input, self.result())
            && let Some((op, options)) = mode.operation()
        {
            writeln!(
                declarations,
                "const {result_binding} = {op}({}, {}{options});",
                self.last_binding(),
                neighbor.binding
            )
            .unwrap();
        }
        declarations.push_str(&self.suffix);
        declarations
    }

    fn last_binding(&self) -> &str {
        match &self.input {
            Input::Sketch { binding, .. } => binding,
            Input::Solid { steps, .. } => steps.last().unwrap(),
        }
    }

    fn result_id(&self) -> &str {
        match &self.input {
            Input::Solid { id, .. } => id,
            Input::Sketch { binding, .. } => binding,
        }
    }

    fn preview_binding(&self) -> &str {
        if let Input::Solid { result_binding, .. } = &self.input
            && self
                .result()
                .is_some_and(|(_, mode)| mode.operation().is_some())
        {
            result_binding
        } else {
            self.last_binding()
        }
    }

    fn validated_distance(&self) -> Result<f64, &'static str> {
        match &self.input {
            Input::Sketch { .. } => input_distance(&self.field)
                .filter(|d| *d > 0.)
                .ok_or("Enter a positive distance"),
            Input::Solid { faces, .. } => {
                let distance = input_distance(&self.field)
                    .filter(|d| *d != 0.)
                    .ok_or("Enter a nonzero distance")?;
                if faces
                    .iter()
                    .any(|face| face.thickness.is_some_and(|depth| distance <= -depth))
                {
                    return Err("Push must leave some thickness");
                }
                Ok(distance)
            }
        }
    }

    fn axis(&self) -> ([f64; 3], [f64; 3]) {
        match &self.input {
            Input::Sketch { anchor, normal, .. } => (*anchor, *normal),
            Input::Solid { faces, .. } => {
                let face = faces.last().unwrap();
                (face.anchor, face.normal)
            }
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
    if boundary.is_none() && profile.single_profile().is_none() {
        return Err("Select a sketch face first".into());
    }
    let anchor = sketch_anchor(outline, boundary.as_ref())?;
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
        Input::Sketch {
            id: sketch.into(),
            binding,
            selection,
            boundary,
            anchor,
            normal: outline.plane.normal(),
        },
        site,
        tx,
    );
    Ok(())
}

fn sketch_anchor(
    outline: &scadence_openscad::SketchOutline,
    boundary: Option<&Boundary>,
) -> Result<[f64; 3], String> {
    if let Some(paths) = boundary {
        let loops = outline
            .topology
            .as_ref()
            .ok_or("No selectable faces")?
            .resolve(paths)?;
        center(
            loops
                .into_iter()
                .flatten()
                .map(|uv| outline.plane.world(uv)),
        )
        .ok_or_else(|| "Select a sketch face first".into())
    } else {
        center(outline.contours.iter().flatten().map(|p| p.map(f64::from)))
            .ok_or_else(|| "No closed sketch outline".into())
    }
}

pub(super) fn start_solid(tab: &mut Tab, tx: &mut Tx) -> Result<(), String> {
    start_solid_tool(tab, false, None, tx)
}

pub(super) fn start_move(tab: &mut Tab, tx: &mut Tx) -> Result<(), String> {
    start_move_on_axis(tab, None, tx)
}

pub(super) fn start_move_on_axis(
    tab: &mut Tab,
    axis: Option<usize>,
    tx: &mut Tx,
) -> Result<(), String> {
    start_solid_tool(tab, true, axis, tx)
}

fn start_solid_tool(
    tab: &mut Tab,
    moving: bool,
    axis: Option<usize>,
    tx: &mut Tx,
) -> Result<(), String> {
    let source = &tab.document.edit.text;
    let model = model::read(source)?;
    let (target, faces) = if moving {
        solid_selection::moveable_solid_faces(tab, &model, axis)
            .ok_or("Select compatible Move Face handles on the same body")?
    } else {
        solid_selection::extrudable_solid_faces(tab, &model)
            .ok_or(if solid_selection::one_face_selected(tab) {
                "This face can’t be extruded. Try a box face, a planar outside face of a finished sketch extrusion, or a straight wall of a convex profile."
            } else {
                "Select compatible planar faces on one body to extrude them together."
            })?
    };
    let steps = step_bindings(&model, if moving { 1 } else { faces.len() });
    let [_, result_binding] = model.next_output_bindings(["body", "overlap"]);
    let mut site = model.declaration_site(source);
    let attachments = if moving && target.has_box_faces() {
        attachment_transfers(&model, source, &target.binding, &steps[0], &mut site)
    } else {
        Vec::new()
    };
    let input = Input::Solid {
        id: target.body.id.clone(),
        target: target.binding.clone(),
        moving,
        moving_axis: axis,
        attachments,
        faces,
        steps,
        result_binding,
    };
    start_draft(tab, input, site, tx);
    Ok(())
}

/// Only independent sketches tied to the current box step can be moved past
/// the new declaration. Never rewrite an explicit historical or consumed sketch.
fn attachment_transfers(
    model: &model::Model,
    source: &str,
    target: &str,
    output: &str,
    site: &mut (Range<usize>, String, String),
) -> Vec<AttachmentTransfer> {
    let (range, prefix, _) = site;
    let sketches: Vec<_> = model.sketches.iter().filter_map(|sketch| {
        let attachment = sketch.attachment.as_ref().filter(|a| a.target == target)?;
        let plane = sketch.attachment_span.as_ref()?;
        if sketch.declaration.end > range.start || model.features.iter().any(|feature|
            matches!(&feature.geometry, model::Geometry::Extrude { sketch: input, .. } if input == &sketch.item.id)
        ) { return None; }
        Some((sketch, attachment.face, plane))
    }).collect();
    let Some((first, _, _)) = sketches.first() else {
        return Vec::new();
    };
    let start = first.declaration.start;
    prefix.insert_str(0, &source[start..range.start]);
    range.start = start;
    sketches
        .into_iter()
        .map(|(sketch, face, plane)| {
            let span = &sketch.declaration;
            let mut declaration = source[span.clone()].to_owned();
            declaration.replace_range(
                plane.start - span.start..plane.end - span.start,
                &format!("{output}.face({:?})", face.name()),
            );
            AttachmentTransfer {
                face,
                before: span.start - start..span.end - start,
                declaration,
            }
        })
        .collect()
}

fn step_bindings(model: &model::Model, count: usize) -> Vec<String> {
    model
        .output_bindings(["body", "overlap"])
        .take(count)
        .map(|[step, _]| step)
        .collect()
}

fn start_draft(
    tab: &mut Tab,
    input: Input,
    (range, prefix, suffix): (Range<usize>, String, String),
    tx: &mut Tx,
) {
    cancel_tools(tab);
    tab.model_ui.error = None;
    tab.camera.framing.get_or_insert(Framing::SKETCH);
    tab.model_ui.draft_version += 1;
    let mut field = TextEdit::new("10");
    field.set_selection(0, 2);
    tab.model_ui.extrude = Some(Draft {
        base: tab.render_revision(),
        version: tab.model_ui.draft_version,
        input,
        range,
        prefix,
        suffix,
        field,
        distance: Some(10.),
        preview: None,
        error: None,
        overlaps: None,
        choice: None,
        pending_confirmation: false,
    });
    tx.focus_in("model-extrude-distance", "input", false);
}

pub(super) fn repick(tab: &mut Tab, ray: crate::solid_mesh::Ray) {
    let Some(Draft {
        input: Input::Solid { id, moving, .. },
        ..
    }) = current(tab)
    else {
        return;
    };
    let Some(source_mesh) = tab.preview.solids.get(id) else {
        return;
    };
    let displayed = mesh(tab).map_or(source_mesh.as_ref(), |draft| draft.geometry.as_ref());
    let Some(hit) = displayed.hit(ray, f64::INFINITY) else {
        return;
    };
    if tab.preview.solids.iter().any(|(body, mesh)| {
        body != id
            && !tab.model_ui.hidden_bodies.contains(body)
            && !replaces_body(tab, body)
            && mesh
                .hit(ray, hit.depth)
                .is_some_and(|other| other.depth < hit.depth)
    }) {
        return;
    }
    let Some(patch) = hit.patch else {
        return;
    };
    let Ok(model) = model::read(&tab.document.edit.text) else {
        return;
    };
    let Some(feature) = model.feature(id) else {
        return;
    };
    let source_walls = tab.preview.sketch_walls.get(id).map(Vec::as_slice);
    let displayed_walls = current(tab)
        .and_then(|draft| draft.preview.as_ref())
        .map(|preview| preview.walls.as_slice())
        .or(source_walls);
    let moving = *moving;
    let source_slots = tab
        .preview
        .move_slots
        .get(id)
        .map_or(&[][..], Vec::as_slice);
    let displayed_slots = current(tab)
        .and_then(|draft| draft.preview.as_ref())
        .map_or(source_slots, |preview| preview.slots.as_slice());
    let pick = |mesh: &Geometry, patch, walls, slots: &[model::MoveSlot]| {
        if moving {
            solid_selection::movable_face(&model, feature, mesh, patch, slots, None)
        } else {
            solid_selection::solid_face(&model, feature, mesh, patch, walls)
        }
    };
    let Some(display_face) = pick(displayed, patch, displayed_walls, displayed_slots) else {
        return;
    };
    // Only the original faces are eligible; newly generated draft faces are not references.
    let original = if std::ptr::eq(displayed, source_mesh.as_ref()) {
        Some((patch, display_face))
    } else {
        (0..source_mesh.patches.len()).find_map(|i| {
            pick(source_mesh, i, source_walls, source_slots)
                .filter(|face| face.reference == display_face.reference)
                .map(|face| (i, face))
        })
    };
    let Some((patch, face)) = original else {
        return;
    };
    let id = id.clone();
    let draft = tab.model_ui.extrude.as_mut().unwrap();
    let Input::Solid { faces, steps, .. } = &mut draft.input else {
        return;
    };
    if let Some(i) = faces.iter().position(|f| f.reference == face.reference) {
        if faces.len() == 1 {
            return;
        }
        faces.remove(i);
    } else {
        faces.push(face);
    }
    *steps = step_bindings(&model, if moving { 1 } else { faces.len() });
    draft.overlaps = None;
    draft.choice = None;
    invalidate_preview(draft, &mut tab.model_ui.draft_version);
    solid_selection::toggle_extrude_face(tab, &id, patch);
    accept_distance(tab);
}

fn set_mode(tab: &mut Tab, mode: ResultMode, tx: &mut Tx) {
    let Some((neighbor, active)) = current(tab).and_then(Draft::result) else {
        return;
    };
    if active == mode {
        return;
    }
    let id = neighbor.id.clone();
    let draft = tab.model_ui.extrude.as_mut().unwrap();
    draft.choice = Some((id, mode));
    invalidate_preview(draft, &mut tab.model_ui.draft_version);
    tx.wake_after(std::time::Duration::ZERO);
}

fn invalidate_preview(draft: &mut Draft, version: &mut u64) {
    *version += 1;
    draft.version = *version;
    draft.error = None;
    draft.pending_confirmation = false;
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
    } else {
        accept_distance(tab);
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
    let revision = tab.render_revision();
    let Some(draft) = tab
        .model_ui
        .extrude
        .as_mut()
        .filter(|draft| draft.base == revision)
    else {
        return;
    };
    let distance = draft.validated_distance().ok();
    if draft.distance != distance {
        draft.distance = distance;
        draft.overlaps = None;
        invalidate_preview(draft, &mut tab.model_ui.draft_version);
    }
}

pub(crate) fn replay_sketch(
    tab: &mut Tab,
    sketch: &str,
    boundary: Option<Boundary>,
    anchor: [f64; 3],
    normal: [f64; 3],
    distance: f64,
    field: &str,
) {
    tab.model_ui.extrude = Some(Draft {
        base: tab.render_revision(),
        version: 0,
        input: Input::Sketch {
            id: sketch.to_owned(),
            binding: String::new(),
            selection: String::new(),
            boundary,
            anchor,
            normal,
        },
        range: 0..0,
        prefix: String::new(),
        suffix: String::new(),
        field: TextEdit::new(field),
        distance: Some(distance),
        preview: None,
        error: None,
        overlaps: None,
        choice: None,
        pending_confirmation: false,
    });
}

pub fn current(tab: &Tab) -> Option<&Draft> {
    tab.model_ui
        .extrude
        .as_ref()
        .filter(|draft| draft.base == tab.render_revision())
}

pub fn moving(tab: &Tab) -> bool {
    current(tab).is_some_and(Draft::moving)
}

pub fn preview_token(tab: &Tab) -> Option<u64> {
    let draft = current(tab)?;
    draft.distance.map(|_| draft.version)
}

pub fn solidcraft_draft_body(tab: &Tab) -> Option<&str> {
    let draft = current(tab)?;
    let Input::Solid { faces, moving, .. } = &draft.input else {
        return None;
    };
    let [face] = faces.as_slice() else {
        return None;
    };
    let distance = draft.distance?;
    let eligible = if *moving {
        distance != 0. && face.reference.starts_with('"')
    } else {
        distance > 0.
            && face.reference.starts_with("face(")
            && draft
                .result()
                .is_none_or(|(_, mode)| mode.operation().is_none())
    };
    eligible.then(|| draft.result_id())
}

pub fn candidate(tab: &Tab) -> Option<String> {
    let draft = current(tab)?;
    let mut source = tab.document.edit.text.clone();
    source.replace_range(draft.range.clone(), &draft.replacement(draft.distance?));
    Some(source)
}

pub fn overlap_probe(tab: &Tab) -> Option<String> {
    let draft = current(tab)?;
    (draft.solid() && !draft.moving() && draft.overlaps.is_none()).then(|| draft.result_id().into())
}

pub fn preview_body(tab: &Tab) -> Option<&str> {
    Some(current(tab)?.result_id())
}

pub fn publish(
    tab: &mut Tab,
    version: u64,
    output: Result<Rendered, String>,
    geometry: Option<Arc<Geometry>>,
    solidcraft: Option<crate::solidcraft::PreviewEngine>,
) {
    if preview_token(tab) != Some(version) {
        return;
    }
    let draft = tab.model_ui.extrude.as_mut().unwrap();
    let probing = draft.solid() && !draft.moving() && draft.overlaps.is_none();
    match output.and_then(|mut out| {
        if let Input::Solid { steps, .. } = &draft.input
            && let Some(issue) = steps.iter().find_map(|step| out.step_issues.get(step))
        {
            return Err(issue.message.clone());
        }
        if let Some(issue) = out.step_issues.get(draft.preview_binding()) {
            return Err(issue.message.clone());
        }
        let mesh = out
            .bodies
            .into_iter()
            .find(|(id, _)| id == draft.result_id())
            .zip(geometry)
            .map(|((_, mesh), geometry)| DraftMesh {
                mesh: Arc::new(mesh),
                geometry,
            })
            .ok_or("The extrusion produces no solid")?;
        let walls = out
            .sketch_walls
            .remove(draft.result_id())
            .unwrap_or_default();
        let slots = out.move_slots.remove(draft.result_id()).unwrap_or_default();
        Ok((mesh, out.overlaps, walls, slots))
    }) {
        Ok((mesh, overlaps, walls, slots)) => {
            if probing {
                if !matches!(overlaps.as_slice(), [neighbor] if draft.choice.as_ref().is_some_and(|(id, _)| id == &neighbor.id))
                {
                    draft.choice = None;
                }
                draft.overlaps = Some(overlaps);
                if draft
                    .result()
                    .is_some_and(|(_, mode)| mode.operation().is_some())
                {
                    invalidate_preview(draft, &mut tab.model_ui.draft_version);
                    return;
                }
            }
            let replaced_neighbor = draft.result().and_then(|(neighbor, mode)| {
                matches!(mode, ResultMode::Union | ResultMode::Intersect)
                    .then(|| neighbor.id.clone())
            });
            draft.preview = Some(PreviewMesh {
                version,
                mesh,
                solidcraft,
                replaced_neighbor,
                walls,
                slots,
            });
            draft.error = None;
            draft.pending_confirmation = false;
        }
        Err(error) => {
            draft.error = Some(error);
            draft.pending_confirmation = false;
        }
    }
}

pub fn mesh(tab: &Tab) -> Option<&DraftMesh> {
    current(tab)?.preview.as_ref().map(|preview| &preview.mesh)
}

pub fn replaces_body(tab: &Tab, id: &str) -> bool {
    current(tab).is_some_and(|draft| {
        draft.solid()
            && draft.preview.as_ref().is_some_and(|preview| {
                draft.result_id() == id || preview.replaced_neighbor.as_deref() == Some(id)
            })
    })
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
    if !draft.preview_ready() {
        tab.model_ui.extrude.as_mut().unwrap().pending_confirmation = true;
        return false;
    }
    let draft = tab.model_ui.extrude.take().unwrap();
    let text = draft.replacement(distance);
    let edit = &mut tab.document.edit;
    edit.set_selection(draft.range.start, draft.range.end);
    edit.insert_user(&text);
    tab.model_ui.history = true;
    let binding = draft.preview_binding().to_owned();
    tab.model_ui.inspected_extrude = Some(binding);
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
        Input::Sketch { id, boundary, .. } => (id, boundary),
        Input::Solid { faces, .. } => {
            for edge in faces.iter().flat_map(|face| &face.edges) {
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
            for path in paths {
                shape = shape.stroke(
                    path.iter()
                        .chain(path.first())
                        .map(|&uv| projection.screen(outline.plane.world(uv)))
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

fn distance_steps(tab: &Tab, draft: &Draft) -> [Option<f64>; 2] {
    let step = snapping::grid_step(tab).unwrap_or(1.);
    [-step, step].map(|delta| {
        let distance = input_distance(&draft.field)?;
        let next = distance + delta;
        (next.is_finite() && (draft.solid() || next > 0.) && next != distance).then_some(next)
    })
}

pub fn focus_result(tab: &Tab, tx: &mut Tx) -> bool {
    let Some((_, mode)) = current(tab).and_then(Draft::result) else {
        return false;
    };
    let key = match mode {
        ResultMode::Separate => "model-extrude-result-new",
        ResultMode::Union => "model-extrude-result-union",
        ResultMode::Intersect => "model-extrude-result-intersect",
        ResultMode::Subtract => "model-extrude-result-subtract",
    };
    tx.focus(key, false);
    true
}

fn result_group(kit: &Kit, id: crate::tabs::TabId, neighbor: &Overlap, active: ResultMode) -> El {
    let labels = ["New Body", "Union", "Intersect", "Subtract"];
    let keys = ["new", "union", "intersect", "subtract"];
    let mut group = rune_kit_core::SegmentedControl::new(
        &labels,
        ResultMode::ALL.iter().position(|m| *m == active),
    )
    .key("model-extrude-results")
    .label("Extrusion result")
    .icon_only(true)
    .segment_size(32., 28.)
    .on_pick(move |state: &mut State, index, tx| {
        if let Some(tab) = state.tabs.get_mut(id)
            && let Some(&mode) = ResultMode::ALL.get(index)
        {
            set_mode(tab, mode, tx);
        }
    });
    for (i, mode) in ResultMode::ALL.into_iter().enumerate() {
        group = group
            .segment_key(i, format!("model-extrude-result-{}", keys[i]))
            .icon_with(i, move |ink| result_icon(mode, ink));
    }
    group = group.help(0, "New Body · keep the resized solid separate");
    col()
        .gap(4.)
        .key("model-extrude-overlap")
        .child(
            text(format!("Overlaps {}", neighbor.name))
                .font(type_::LABEL)
                .color(kit.c.text_muted)
                .truncate_fade()
                .key("model-extrude-neighbor"),
        )
        .child(group.build(kit))
}

fn result_icon(mode: ResultMode, ink: rune::Color) -> El {
    let left = [[1., 2.], [10., 2.], [10., 11.], [1., 11.]];
    let right = [[6., 5.], [15., 5.], [15., 14.], [6., 14.]];
    let shared = [[6., 5.], [10., 5.], [10., 11.], [6., 11.]];
    let outline = |shape: Shape, path: [[f32; 2]; 4]| {
        shape.stroke(
            path.into_iter().chain([path[0]]).collect::<Vec<_>>(),
            1.,
            ink,
        )
    };
    let shape = Shape::new();
    let shape = match mode {
        ResultMode::Separate => {
            shape.fill([[3., 3.], [13., 3.], [13., 13.], [3., 13.]].to_vec(), ink)
        }
        ResultMode::Union => shape.fill(left.to_vec(), ink).fill(right.to_vec(), ink),
        ResultMode::Intersect => outline(outline(shape, left), right).fill(shared.to_vec(), ink),
        ResultMode::Subtract => outline(shape, right).fill(
            vec![
                [1., 2.],
                [10., 2.],
                [10., 5.],
                [6., 5.],
                [6., 11.],
                [1., 11.],
            ],
            ink,
        ),
    };
    canvas(shape).size(16., 16.).inert()
}

fn selected_face_axis(tab: &Tab) -> Option<([f64; 3], [f64; 3], bool, bool)> {
    if !solid_selection::idle(tab) {
        return None;
    }
    if let Ok((id, boundary)) = solid_selection::extrude_region_boundary(tab) {
        let outline = sketch_faces::outline(tab, id)?;
        return Some((
            sketch_anchor(outline, Some(&boundary)).ok()?,
            outline.plane.normal(),
            false,
            false,
        ));
    }
    solid_selection::face_selection(tab)?;
    let model = model::read(&tab.document.edit.text).ok()?;
    let movable = solid_selection::moveable_solid_faces(tab, &model, None);
    let moving = movable.is_some();
    let (_, faces) = movable.or_else(|| solid_selection::extrudable_solid_faces(tab, &model))?;
    let face = faces.last()?;
    Some((face.anchor, face.normal, true, moving))
}

pub fn overlay(tab: &Tab, kit: &Kit, size: [f32; 2]) -> Option<El> {
    if current(tab).is_none()
        && solid_selection::selected_treatment(tab)
            .is_some_and(crate::solid_mesh::TreatmentPick::is_treated)
    {
        return None;
    }
    let layer = || {
        col()
            .key("model-extrude-overlay")
            .pin(Some(0.), Some(0.), None, None)
            .size(size[0], size[1])
    };
    if let Some(overlay) = distance_overlay(tab, kit, size, None) {
        return Some(layer().child(overlay));
    }
    if !solid_selection::idle(tab) || !solid_selection::one_face_selected(tab) {
        return None;
    }
    let model = model::read(&tab.document.edit.text).ok()?;
    let choices: Vec<_> = (0..3)
        .filter_map(|axis| {
            let (_, faces) = solid_selection::moveable_solid_faces(tab, &model, Some(axis))?;
            let face = faces.first()?;
            distance_overlay(tab, kit, size, Some((axis, face.anchor, face.normal)))
        })
        .collect();
    (!choices.is_empty()).then(|| layer().children(choices))
}

fn distance_overlay(
    tab: &Tab,
    kit: &Kit,
    size: [f32; 2],
    alternative: Option<(usize, [f64; 3], [f64; 3])>,
) -> Option<El> {
    let draft = current(tab);
    let resize_axis = alternative.map(|(axis, _, _)| axis).or_else(|| {
        if let Input::Solid { moving_axis, .. } = &draft?.input {
            *moving_axis
        } else {
            None
        }
    });
    let (anchor, normal, can_push, moving) = if let Some(draft) = draft {
        let (anchor, normal) = draft.axis();
        (anchor, normal, draft.solid(), draft.moving())
    } else if let Some((_, anchor, normal)) = alternative {
        (anchor, normal, true, true)
    } else {
        selected_face_axis(tab)?
    };
    let id = tab.id;
    let projection = Projection::current(tab, size);
    let base = projection.screen(anchor);
    let (delta, rate) = projection.drag_axis(anchor, normal);
    let projected_distance = move |distance: f64| distance / (1. + rate * distance).max(0.02);
    let pixels = delta[0].hypot(delta[1]);
    let direction = delta.map(|v| (v / pixels) as f32);
    let offset = if let Some(distance) = draft.and_then(|draft| draft.distance) {
        let signed = pixels * projected_distance(distance);
        if can_push { signed } else { signed.max(28.) }
    } else {
        28.
    } as f32;
    let tip = [
        (base[0] + offset * direction[0]).clamp(16., size[0].max(34.) - 16.),
        (base[1] + offset * direction[1]).clamp(18., size[1].max(38.) - 20.),
    ];
    let ink = rune::Color::srgb(0xd1f6ff);
    let contrast = rune::Color::srgb(0x10212c);
    let arrow = {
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
            .key(resize_axis.map_or_else(
                || "model-extrude-arrow".into(),
                |axis| format!("model-move-face-arrow-{}", ["X", "Y", "Z"][axis]),
            ))
            .label(if moving {
                "Drag to Move Face"
            } else {
                "Drag extrusion distance"
            })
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
                    if current(tab).is_some() {
                        accept_distance(tab);
                        d.data_xy[0] =
                            current(tab).and_then(|draft| draft.distance).unwrap_or(0.) as f32;
                    } else if solid_selection::idle(tab) {
                        let started = if moving {
                            start_move_on_axis(tab, resize_axis, tx)
                        } else if can_push {
                            start_solid(tab, tx)
                        } else {
                            solid_selection::extrude_regions(tab, tx)
                        };
                        match started {
                            Ok(()) => {
                                if let Some(draft) = tab.model_ui.extrude.as_mut() {
                                    draft.field = TextEdit::new("0");
                                    draft.field.set_selection(0, 1);
                                }
                                accept_distance(tab);
                            }
                            Err(error) => tab.model_ui.error = Some(error),
                        }
                        d.data_xy[0] = 0.;
                        tx.wake_after(std::time::Duration::ZERO);
                    }
                } else {
                    let step = snapping::grid_step(tab).unwrap_or(0.01);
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
                    if input_distance(&draft.field) != Some(distance) {
                        draft.field = TextEdit::new(format!("{distance}"));
                    }
                    accept_distance(tab);
                    tx.wake_after(std::time::Duration::ZERO);
                }
            })
    };
    let shaft = {
        canvas(Shape::new().stroke(vec![base, tip], 5.5, contrast).stroke(
            vec![base, tip],
            2.5,
            ink,
        ))
        .size(size[0], size[1])
        .pin(Some(0.), Some(0.), None, None)
        .inert()
    };
    let overlay = col()
        .key(resize_axis.map_or_else(
            || "model-extent-draft".into(),
            |axis| format!("model-extent-draft-{axis}"),
        ))
        .pin(Some(0.), Some(0.), None, None)
        .size(size[0], size[1])
        .child(shaft)
        .child(arrow);
    let Some(draft) = draft else {
        return Some(overlay);
    };
    let input = TextInput::new(&draft.field)
        .label(if moving {
            "Move distance in millimeters"
        } else {
            "Extrusion distance in millimeters"
        })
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
        .on_submit(move |s: &mut State, tx: &mut Tx| confirm(s, id, tx));
    let field = parameters::stepped_input(
        input,
        kit,
        if moving {
            "move distance"
        } else {
            "extrusion distance"
        },
        "model-extrude-distance",
        distance_steps(tab, draft),
        move |s: &mut State, tx: &mut Tx, next: f64| {
            if let Some(tab) = s.tabs.get_mut(id)
                && current(tab).is_some()
                && let Some(draft) = tab.model_ui.extrude.as_mut()
            {
                draft.field = TextEdit::new(next.to_string());
                accept_distance(tab);
                tx.wake_after(std::time::Duration::ZERO);
            }
        },
    )
    .build(kit)
    .w(134.)
    .key("model-extrude-distance");
    let result = draft.result();
    let max_width = if result.is_some() { 224. } else { 180. };
    let [panel_x, panel_y] = tool_panel_position(
        tip,
        size,
        [max_width, if result.is_some() { 132. } else { 100. }],
    );
    let mut controls = col()
        .key("model-extrude-controls")
        .gap(4.)
        .padding(6.)
        .max_w(max_width)
        .radius(6.)
        .fill(kit.c.layer_01)
        .hit()
        .pin(Some(panel_x), Some(panel_y), None, None)
        .child(
            row().gap(4.).items_center().child(field).child(
                text("mm")
                    .font(type_::BODY)
                    .color(tok::theme(true).text_secondary),
            ),
        )
        .children(result.map(|(neighbor, active)| result_group(kit, id, neighbor, active)));
    let error = if draft.distance.is_none() {
        draft.validated_distance().err()
    } else {
        draft.error.as_deref()
    }
    .or(draft
        .pending_confirmation
        .then_some("Wait for the current preview, then confirm."))
    .or(draft
        .overlaps
        .as_ref()
        .is_some_and(|bodies| bodies.len() > 1)
        .then_some("Several bodies overlap. The resize will stay separate."))
    .or_else(|| {
        draft
            .preview
            .as_ref()
            .filter(|preview| preview.version == draft.version)
            .and_then(|preview| preview.solidcraft)
            .map(crate::solidcraft::PreviewEngine::draft_status)
    });
    if let Some(error) = error {
        controls = controls.child(
            text(error)
                .font(type_::BODY)
                .color(tok::theme(true).text_secondary)
                .key("model-extrude-status"),
        );
    }
    Some(overlay.child(controls))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn publish_preview(tab: &mut Tab, version: u64, output: Result<Rendered, String>) {
        let geometry = output.as_ref().ok().and_then(|rendered| {
            let id = preview_body(tab)?;
            let (_, mesh) = rendered.bodies.iter().find(|(body, _)| body == id)?;
            Some(Arc::new(Geometry::new(mesh, false, false)))
        });
        publish(tab, version, output, geometry, None);
    }

    #[test]
    fn stale_overlap_cannot_replace_the_latest_resize_preview() {
        let source = "// scadence-model:1\nconst plate = box({ size: [10,10,10] });\nconst neighbor = box({ at: [12,0,0], size: [5,10,10] });\n";
        let mut tabs = crate::tabs::Tabs::default();
        tabs.new_untitled();
        let tab = tabs.active_mut().unwrap();
        tab.document.edit.replace_text(source);
        tab.model_ui.draft_version = 1;
        tab.model_ui.extrude = Some(Draft {
            base: tab.render_revision(),
            version: 1,
            input: Input::Solid {
                id: "plate".into(),
                target: "plate".into(),
                moving: false,
                moving_axis: None,
                attachments: Vec::new(),
                faces: vec![solid_selection::ExtrudableFace {
                    reference: "face(\"right\")".into(),
                    anchor: [10., 5., 5.],
                    normal: [1., 0., 0.],
                    thickness: Some(10.),
                    edges: vec![],
                }],
                steps: vec!["resized".into()],
                result_binding: "combined".into(),
            },
            range: source.len()..source.len(),
            prefix: String::new(),
            suffix: String::new(),
            field: TextEdit::new("5"),
            distance: Some(5.),
            preview: None,
            error: None,
            overlaps: None,
            choice: None,
            pending_confirmation: false,
        });
        let older =
            scadence_openscad::render_model_draft(&candidate(tab).unwrap(), None, Some("plate"))
                .result;
        assert_eq!(older.as_ref().unwrap().overlaps.len(), 1);
        tab.model_ui.extrude.as_mut().unwrap().field = TextEdit::new("2");
        accept_distance(tab);
        let newest = preview_token(tab).unwrap();
        assert!(!commit(tab));
        publish_preview(tab, 1, older);
        assert!(current(tab).unwrap().overlaps.is_none() && mesh(tab).is_none());
        let current_output =
            scadence_openscad::render_model_draft(&candidate(tab).unwrap(), None, Some("plate"))
                .result;
        publish_preview(tab, newest, current_output);
        assert!(current(tab).unwrap().overlaps.as_ref().unwrap().is_empty());
        let shown = mesh(tab).unwrap().mesh.clone();
        tab.model_ui.extrude.as_mut().unwrap().field = TextEdit::new("1");
        accept_distance(tab);
        assert!(Arc::ptr_eq(&mesh(tab).unwrap().mesh, &shown));
        assert!(replaces_body(tab, "plate"));
        assert!(!commit(tab));
        assert_eq!(tab.document.edit.text, source);
        let latest = preview_token(tab).unwrap();
        let output =
            scadence_openscad::render_model_draft(&candidate(tab).unwrap(), None, Some("plate"))
                .result;
        publish_preview(tab, latest, output);
        assert!(!Arc::ptr_eq(&mesh(tab).unwrap().mesh, &shown));
        assert!(commit(tab));
        assert!(tab.document.edit.text.contains("distance: 1"));
        assert!(!tab.document.edit.text.contains("union("));
    }
}
