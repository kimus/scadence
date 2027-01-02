use super::*;
use crate::{preview::Projection, solid_mesh::TreatmentPick};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Edge {
    Box(model::BoxEdge),
    Seam(usize),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Selection {
    sketch: Option<String>,
    bodies: BTreeSet<String>,
    faces: Vec<(String, usize)>,
    edges: Vec<(String, Edge)>, // Pick order; the last edge owns the drag handle.
    regions: BTreeSet<(String, usize)>,
    opening_batch: Vec<model::SlotRim>,
}

enum ViewportHit<'a> {
    Solid(&'a str, Option<usize>),
    Edge(&'a str, Edge),
    Region(&'a str, usize),
}

impl Selection {
    pub(super) fn contains_item(&self, id: &str) -> bool {
        self.sketch.as_deref() == Some(id) || self.bodies.contains(id)
    }

    pub(super) fn has_region_in(&self, id: &str) -> bool {
        self.regions.iter().any(|(sketch, _)| sketch == id)
    }

    pub(super) fn sketch_target(&self) -> Option<&str> {
        if let Some((sketch, _)) = self.regions.first()
            && self.bodies.is_empty()
            && self.faces.is_empty()
            && self.edges.is_empty()
            && self.regions.iter().all(|(id, _)| id == sketch)
        {
            return Some(sketch);
        }
        self.sketch.as_deref()
    }

    pub(super) fn single_item(&self) -> Option<&str> {
        if !self.regions.is_empty() || !self.edges.is_empty() {
            return None;
        }
        self.sketch.as_deref().or_else(|| {
            if self.bodies.len() == 1 && self.faces.is_empty() {
                self.bodies.first().map(String::as_str)
            } else {
                None
            }
        })
    }

    pub(super) fn has_multiple_bodies(&self) -> bool {
        self.bodies.len() > 1
            && self.sketch.is_none()
            && self.faces.is_empty()
            && self.edges.is_empty()
            && self.regions.is_empty()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.sketch.is_none()
            && self.bodies.is_empty()
            && self.faces.is_empty()
            && self.edges.is_empty()
            && self.regions.is_empty()
    }

    fn add_body(&mut self, id: &str) {
        self.opening_batch.clear();
        self.sketch = None;
        self.faces.retain(|(body, _)| body != id);
        self.edges.retain(|(body, _)| body != id);
        self.bodies.insert(id.into());
    }

    fn toggle_edge(&mut self, id: &str, edge: Edge) -> bool {
        if let Some(index) = self
            .edges
            .iter()
            .position(|(body, selected)| body == id && *selected == edge)
        {
            self.edges.remove(index);
            false
        } else {
            self.edges.push((id.into(), edge));
            true
        }
    }

    fn toggle_face(&mut self, id: &str, patch: usize) {
        if self.bodies.contains(id) {
            return;
        }
        self.sketch = None;
        if let Some(i) = self
            .faces
            .iter()
            .position(|(body, face)| body == id && *face == patch)
        {
            self.faces.remove(i);
        } else {
            self.faces.push((id.into(), patch));
        }
    }

    fn press(&mut self, hit: Option<ViewportHit<'_>>, shift: bool, double: bool) {
        self.opening_batch.clear();
        match hit {
            Some(ViewportHit::Solid(body, _) | ViewportHit::Edge(body, _)) if double => {
                if !shift {
                    *self = Self::default();
                }
                self.add_body(body);
            }
            Some(ViewportHit::Solid(body, Some(face))) => {
                if !shift {
                    *self = Self::default();
                }
                self.toggle_face(body, face);
            }
            Some(ViewportHit::Edge(body, edge)) => {
                if !shift {
                    *self = Self::default();
                }
                if !self.bodies.contains(body) {
                    self.sketch = None;
                    self.toggle_edge(body, edge);
                }
            }
            Some(ViewportHit::Region(sketch, face)) => {
                if !shift {
                    *self = Self::default();
                }
                self.sketch = None;
                let region = (sketch.into(), face);
                if !self.regions.remove(&region) {
                    self.regions.insert(region);
                }
            }
            None if !shift => *self = Self::default(),
            _ => {}
        }
    }
}

pub(super) fn item(tab: &mut Tab, id: &str, body: bool, shift: bool) {
    cancel_tools(tab);
    let selection = &mut tab.model_ui.selection;
    if body {
        if !shift {
            *selection = Selection::default();
        }
        if !(shift && selection.bodies.remove(id)) {
            selection.add_body(id);
        }
    } else {
        *selection = Selection {
            sketch: Some(id.into()),
            ..Selection::default()
        };
    }
}

pub(super) fn summary(tab: &Tab) -> Option<String> {
    let selection = &tab.model_ui.selection;
    let bodies = selection.bodies.len();
    let faces = selection.faces.len();
    let bodies = if bodies > 0 {
        Some(format!(
            "{bodies} {}",
            if bodies == 1 { "body" } else { "bodies" }
        ))
    } else {
        None
    };
    let faces = if faces > 0 {
        Some(format!(
            "{faces} {}",
            if faces == 1 { "face" } else { "faces" }
        ))
    } else {
        None
    };
    let count = selection.regions.len();
    let regions = (count > 0).then(|| {
        format!(
            "{count} sketch {}",
            if count == 1 { "region" } else { "regions" }
        )
    });
    let count = selection.edges.len();
    let edges =
        (count > 0).then(|| format!("{count} {}", if count == 1 { "edge" } else { "edges" }));
    let sketch = selection.sketch.as_ref().map(|_| "1 sketch".into());
    let parts: Vec<_> = [faces, bodies, edges, regions, sketch]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub fn clear(tab: &mut Tab) -> bool {
    tab.model_ui.before_solid_press = None;
    tab.model_ui.extrude_face_hint = None;
    let selection = std::mem::take(&mut tab.model_ui.selection);
    !selection.is_empty()
}

pub fn preview_replaced(tab: &mut Tab, previous: Option<&crate::render::SolidTopology>) {
    tab.model_ui.extrude_face_hint = None;
    tab.model_ui.before_solid_press = None;
    clear_hover(tab);
    tab.model_ui.selection.faces.retain_mut(|(body, patch)| {
        let remap = || {
            let name = previous?.get(body)?.native_face(*patch)?;
            tab.preview.solids.get(body)?.patch_for_native_face(name)
        };
        let Some(next) = remap() else { return false };
        *patch = next;
        true
    });
    tab.model_ui.selection.edges.clear();
    tab.model_ui.selection.opening_batch.clear();
    tab.model_ui.selection.regions.clear();
    tab.model_ui
        .selection
        .bodies
        .retain(|id| tab.preview.solids.contains_key(id));
    if tab
        .model_ui
        .selection
        .sketch
        .as_ref()
        .is_some_and(|id| !tab.preview.outline.iter().any(|sketch| &sketch.id == id))
    {
        tab.model_ui.selection.sketch = None;
    }
    clear_hover(tab);
    tab.model_ui.before_solid_press = None;
}

fn current(tab: &Tab) -> bool {
    tab.document.is_model()
        && tab.preview.sketch_revision == Some(tab.render_revision())
        && !tab.preview.failed
        && !tab.preview.deferred_solids
}

pub fn idle(tab: &Tab) -> bool {
    current(tab)
        && !workspace::active(tab)
        && tab.model_ui.menu.is_none()
        && !tab.model_ui.split_open
        && !boolean_tool::active(tab)
        && !sketch_faces::is_picking(tab)
        && !placement::active(tab)
        && extrude::current(tab).is_none()
        && edge_treatment::current(tab).is_none()
        && tab.model_ui.pattern.is_none()
}

pub(super) fn body_at(tab: &Tab, point: [f32; 2], size: [f32; 2]) -> Option<(&str, [f64; 3])> {
    let ray = Projection::current(tab, size).ray(point);
    let (id, hit) = front(tab, ray)?;
    Some((
        id,
        std::array::from_fn(|i| ray.origin[i] + hit.depth * ray.direction[i]),
    ))
}

fn front(tab: &Tab, ray: crate::solid_mesh::Ray) -> Option<(&str, crate::solid_mesh::Hit)> {
    let mut nearest = None;
    for (id, mesh) in &tab.preview.solids {
        if !tab.model_ui.hidden_bodies.contains(id)
            && let Some(hit) = boolean_tool::target_geometry(tab, id).unwrap_or(mesh).hit(
                ray,
                nearest.map_or(f64::INFINITY, |(_, h): (&str, crate::solid_mesh::Hit)| {
                    h.depth
                }),
            )
        {
            nearest = Some((id.as_str(), hit));
        }
    }
    nearest
}

const EDGE_SLOP_SQUARED: f32 = 25.;
const PRECISE_EDGE_SLOP_SQUARED: f32 = 0.75 * 0.75;

fn edge_hit(
    tab: &Tab,
    projection: Projection,
    point: [f32; 2],
    radius_squared: f32,
) -> Option<ViewportHit<'_>> {
    // Front and back lips can project to the same pixel in Top view.
    const SCREEN_TIE: f32 = 0.0025;
    let mut best = (radius_squared, f64::INFINITY);
    let mut picked = None;
    for (id, mesh) in &tab.preview.solids {
        if tab.model_ui.hidden_bodies.contains(id) {
            continue;
        }
        for (edge, index) in edge_segments(tab, id, mesh) {
            let segment = mesh.edges[index as usize].segment;
            let Some(([a, b], [wa, wb])) = projection.segment(segment.map(|p| p.map(f64::from)))
            else {
                continue;
            };
            let [p, q] = [projection.screen(a), projection.screen(b)];
            let [dx, dy] = [q[0] - p[0], q[1] - p[1]];
            let length = dx * dx + dy * dy;
            if length < 1. {
                continue;
            }
            let t = (((point[0] - p[0]) * dx + (point[1] - p[1]) * dy) / length).clamp(0., 1.);
            let sample = [p[0] + dx * t, p[1] + dy * t];
            let distance = (point[0] - sample[0]).powi(2) + (point[1] - sample[1]).powi(2);
            if distance > radius_squared || distance > best.0 + SCREEN_TIE {
                continue;
            }
            let ray = projection.ray(sample);
            let t = f64::from(t);
            let t_world = t * wa / ((1. - t) * wb + t * wa);
            let world = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t_world);
            let depth: f64 = (0..3)
                .map(|i| (world[i] - ray.origin[i]) * ray.direction[i])
                .sum();
            // Compare at the actual edge, not at a cursor several pixels off of it.
            if ((distance - best.0).abs() <= SCREEN_TIE && depth >= best.1)
                || front(tab, ray).is_some_and(|(_, hit)| {
                    hit.depth < depth - projection.world_per_pixel(world) * 0.01
                })
            {
                continue;
            }
            best = (distance, depth);
            picked = Some(ViewportHit::Edge(id, edge));
        }
    }
    picked
}

fn hit(tab: &Tab, point: [f32; 2], size: [f32; 2]) -> Option<ViewportHit<'_>> {
    let projection = Projection::current(tab, size);
    let ray = projection.ray(point);
    let front_solid = front(tab, ray);
    // Keep an exact click on a boundary useful without stealing a nearby
    // click on the treated face, even when the bevel is only a few pixels wide.
    if let Some((id, hit)) = front_solid
        && let Some(patch) = hit.patch
        && tab
            .preview
            .solids
            .get(id)
            .is_some_and(|mesh| mesh.patches[patch].treatment.is_treated())
    {
        return edge_hit(tab, projection, point, PRECISE_EDGE_SLOP_SQUARED)
            .or(Some(ViewportHit::Solid(id, Some(patch))));
    }
    if let Some(edge) = edge_hit(tab, projection, point, EDGE_SLOP_SQUARED) {
        return Some(edge);
    }
    let (mut depth, mut hit) = front_solid.map_or((f64::INFINITY, None), |(id, hit)| {
        (hit.depth, Some(ViewportHit::Solid(id, hit.patch)))
    });
    // A visible sketch region can win the pick, but not through a solid in front.
    // Prefer the solid at equal depth except for a sketch attached to that face.
    for sketch in &tab.preview.outline {
        if tab.model_ui.hidden_sketches.contains(&sketch.id) {
            continue;
        }
        let Some(topology) = &sketch.topology else {
            continue;
        };
        let Some(t) = Projection::sketch_depth(ray, sketch.plane) else {
            continue;
        };
        let point = std::array::from_fn(|i| ray.origin[i] + t * ray.direction[i]);
        let on_host = matches!(hit, Some(ViewportHit::Solid(_, _)))
            && front_solid.is_some_and(|(id, _)| sketch.host.as_deref() == Some(id))
            && (t - depth).abs() <= projection.world_per_pixel(point) * 0.02;
        if t >= depth - 1e-6 && !on_host {
            continue;
        }
        let local = sketch.plane.local(point);
        if let Some(region) = topology.face_at(local) {
            hit = Some(ViewportHit::Region(&sketch.id, region));
            depth = t;
        }
    }
    hit
}

pub fn hover(tab: &mut Tab, point: [f32; 2], size: [f32; 2]) {
    clear_hover(tab);
    if !idle(tab) {
        if current(tab)
            && edge_treatment::current(tab).is_some()
            && let Some(ViewportHit::Edge(id, edge)) = edge_hit(
                tab,
                Projection::current(tab, size),
                point,
                EDGE_SLOP_SQUARED,
            )
            && edge_treatment::can_repick(tab, id, edge)
        {
            tab.model_ui.hovered_edge = Some((id.into(), edge));
        }
        return;
    }
    match hit(tab, point, size) {
        Some(ViewportHit::Solid(id, Some(face))) => {
            tab.model_ui.hovered_face = Some((id.into(), face))
        }
        Some(ViewportHit::Edge(id, edge)) => tab.model_ui.hovered_edge = Some((id.into(), edge)),
        Some(ViewportHit::Region(id, face)) => {
            tab.model_ui.hovered_region = Some((id.into(), face))
        }
        _ => {}
    }
}

pub fn clear_hover(tab: &mut Tab) {
    tab.model_ui.hovered_face = None;
    tab.model_ui.hovered_edge = None;
    tab.model_ui.hovered_region = None;
}

pub fn orbit(tab: &mut Tab) {
    tab.model_ui.before_solid_press = None;
    clear_hover(tab);
}

pub fn click(tab: &mut Tab, point: [f32; 2], size: [f32; 2], shift: bool, count: u32) {
    if count == 0 {
        return;
    }
    if !idle(tab) {
        if current(tab) && extrude::current(tab).is_some() && !count.is_multiple_of(2) {
            extrude::repick(tab, Projection::current(tab, size).ray(point));
            return;
        }
        if current(tab)
            && edge_treatment::current(tab).is_some()
            && !count.is_multiple_of(2)
            && let Some(ViewportHit::Edge(id, edge)) = edge_hit(
                tab,
                Projection::current(tab, size),
                point,
                EDGE_SLOP_SQUARED,
            )
            && edge_treatment::can_repick(tab, id, edge)
        {
            let id = id.to_owned();
            let added = tab.model_ui.selection.toggle_edge(&id, edge);
            edge_treatment::repick(tab, &id, edge, added);
        }
        return;
    }
    tab.model_ui.extrude_face_hint = None;
    let (id, patch, region, edge) = match hit(tab, point, size) {
        Some(ViewportHit::Solid(id, patch)) => (Some(id.to_owned()), patch, false, None),
        Some(ViewportHit::Region(id, face)) => (Some(id.to_owned()), Some(face), true, None),
        Some(ViewportHit::Edge(id, edge)) => (Some(id.to_owned()), None, false, Some(edge)),
        None => (None, None, false, None),
    };
    let double = count.is_multiple_of(2);
    if double {
        if let Some(previous) = tab.model_ui.before_solid_press.take() {
            tab.model_ui.selection = previous;
        }
    } else {
        tab.model_ui.before_solid_press = Some(tab.model_ui.selection.clone());
    }
    let pressed = id.as_deref().map(|id| {
        if let Some(edge) = edge {
            ViewportHit::Edge(id, edge)
        } else if region {
            ViewportHit::Region(id, patch.unwrap())
        } else {
            ViewportHit::Solid(id, patch)
        }
    });
    tab.model_ui.selection.press(pressed, shift, double);
    tab.model_ui.inspected_extrude = None;
}

pub fn faces<'a>(tab: &'a Tab, id: &'a str) -> impl Iterator<Item = usize> + 'a {
    tab.model_ui
        .selection
        .faces
        .iter()
        .filter_map(move |(body, patch)| (current(tab) && body == id).then_some(*patch))
}

pub(super) struct RimPick<'a> {
    pub id: &'a str,
    pub slot: Option<&'a model::SlotRim>,
    pub slot_end: Option<model::SlotEnd>,
    pub planar: Option<model::PlanarRim>,
    pub complete: bool,
    seams: BTreeSet<usize>,
}

impl RimPick<'_> {
    pub fn can_treat(&self) -> bool {
        self.complete || self.slot_end.is_some()
    }
}

pub(super) fn rim_pick<'a>(tab: &'a Tab, model: &model::Model) -> Option<RimPick<'a>> {
    let selection = &tab.model_ui.selection;
    let (id, _) = selection.edges.first()?;
    if !current(tab)
        || !selection.bodies.is_empty()
        || !selection.faces.is_empty()
        || !selection.regions.is_empty()
        || selection.sketch.is_some()
        || tab.model_ui.hidden_bodies.contains(id)
    {
        return None;
    }
    let outer_available = model::top_rim_blank(model, model.feature(id)?).is_some();
    let seams = selection
        .edges
        .iter()
        .map(|(body, edge)| match edge {
            Edge::Seam(index) if body == id => Some(*index),
            _ => None,
        })
        .collect::<Option<BTreeSet<_>>>()?;
    let mesh = tab.preview.solids.get(id)?;
    let rim = mesh.top_rim_from(&seams);
    if let Some(rim) = rim
        .as_ref()
        .filter(|rim| outer_available && mesh.covers_top_outer_rim(rim))
    {
        return Some(RimPick {
            id,
            slot: None,
            slot_end: None,
            planar: None,
            complete: seams == *rim,
            seams: rim.clone(),
        });
    }

    let slots = tab.preview.slot_rims.get(id).map_or(&[][..], Vec::as_slice);
    let arc = if seams.len() == 1 {
        let (segments, tolerance) = mesh.seam_segments(&seams);
        let mut matches = slots.iter().flat_map(|slot| {
            let segments = &segments;
            [model::SlotEnd::Start, model::SlotEnd::End]
                .into_iter()
                .filter(move |&end| slot.matches_end(end, segments.iter().copied(), tolerance))
                .map(move |end| (slot, end))
        });
        let result = matches.next();
        if matches.next().is_some() {
            return None;
        }
        result
    } else {
        None
    };

    if let Some(rim) = rim {
        let (segments, tolerance) = mesh.seam_segments(&rim);
        let mut matches = slots.iter().filter(|slot| {
            segments
                .iter()
                .flatten()
                .all(|p| slot.on_lip(*p, tolerance))
        });
        if let Some(slot) = matches.next() {
            if matches.next().is_some() {
                return None;
            }
            let slot_end = arc
                .filter(|(candidate, _)| slot.reference == candidate.reference)
                .map(|(_, end)| end);
            return Some(RimPick {
                id,
                slot: Some(slot),
                slot_end,
                planar: None,
                complete: seams == rim,
                seams: rim,
            });
        }
    }
    if let Some((slot, end)) = arc {
        return Some(RimPick {
            id,
            slot: Some(slot),
            slot_end: Some(end),
            planar: None,
            complete: true,
            seams,
        });
    }
    // A named seam carries stronger source identity than a discovered perimeter.
    if selected_straight_seams(tab).is_some() {
        return None;
    }
    let (_, raw) = tab.preview.bodies.iter().find(|(body, _)| body == id)?;
    let mut candidates = model::BoxFace::ALL.into_iter().filter_map(|face| {
        let rim = mesh.rim_from_on(face, &seams)?;
        let (segments, _) = mesh.seam_segments(&rim);
        [false, true]
            .into_iter()
            .map(|inner| model::PlanarRim { face, inner })
            .find(|r| r.matches(raw, &segments))
            .map(|r| (r, rim))
    });
    let (planar, rim) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    Some(RimPick {
        id,
        slot: None,
        slot_end: None,
        planar: Some(planar),
        complete: seams == rim,
        seams: rim,
    })
}

pub(super) fn complete_rim(tab: &mut Tab) {
    if let Ok(model) = model::read(&tab.document.edit.text)
        && let Some(rim) = rim_pick(tab, &model)
    {
        tab.model_ui.selection.edges = rim
            .seams
            .into_iter()
            .map(|edge| (rim.id.into(), Edge::Seam(edge)))
            .collect();
        tab.model_ui.before_solid_press = None;
    }
}

pub(super) fn all_slot_rims(tab: &mut Tab, model: &model::Model) {
    let Some(rim) = rim_pick(tab, model).filter(|rim| rim.slot.is_some_and(|s| s.half > 0.)) else {
        return;
    };
    let id = rim.id.to_owned();
    let Some(mesh) = tab.preview.solids.get(&id) else {
        return;
    };
    let Some(slots) = tab.preview.slot_rims.get(&id) else {
        return;
    };
    let mut batch = Vec::new();
    let mut edges = BTreeSet::new();
    for slot in slots.iter().filter(|s| s.half > 0.) {
        let Some(seams) = mesh.opening_seams(slot) else {
            continue;
        };
        if seams.iter().any(|&seam| edges.contains(&seam)) {
            return;
        }
        edges.extend(seams);
        batch.push(slot.clone());
    }
    if !(2..=256).contains(&batch.len()) {
        return;
    }
    tab.model_ui.selection.opening_batch = batch;
    tab.model_ui.selection.edges = edges
        .into_iter()
        .map(|seam| (id.clone(), Edge::Seam(seam)))
        .collect();
    tab.model_ui.before_solid_press = None;
}

pub(super) fn opening_batch(tab: &Tab) -> Option<(&str, &[model::SlotRim])> {
    let selection = &tab.model_ui.selection;
    let (id, _) = selection.edges.first()?;
    (current(tab)
        && !tab.model_ui.hidden_bodies.contains(id)
        && !selection.opening_batch.is_empty())
    .then_some((id, &selection.opening_batch))
}

pub(super) fn treatment_axis(tab: &Tab) -> Option<([f64; 3], [f64; 3])> {
    let (id, edge) = tab.model_ui.selection.edges.last()?;
    let mesh = tab.preview.solids.get(id)?;
    let (_, index) = edge_segments(tab, id, mesh).find(|(candidate, _)| candidate == edge)?;
    let edge = mesh.edges[index as usize];
    let point = std::array::from_fn(|i| {
        (f64::from(edge.segment[0][i]) + f64::from(edge.segment[1][i])) * 0.5
    });
    let direction: [f64; 3] =
        std::array::from_fn(|i| f64::from(edge.normals[0][i] + edge.normals[1][i]));
    let length = direction.iter().map(|n| n * n).sum::<f64>().sqrt();
    (length > 1e-8).then(|| (point, direction.map(|v| v / length)))
}

pub(super) fn selected_solid_owner(tab: &Tab) -> Option<(&str, Option<usize>)> {
    let selection = &tab.model_ui.selection;
    if !current(tab)
        || !selection.regions.is_empty()
        || selection.sketch.is_some()
        || !selection.edges.is_empty()
        || selection.bodies.len() + selection.faces.len() != 1
    {
        return None;
    }
    let (id, patch) = if let Some((id, patch)) = selection.faces.first() {
        (id, Some(*patch))
    } else {
        (selection.bodies.first()?, None)
    };
    (!tab.model_ui.hidden_bodies.contains(id)).then_some((id.as_str(), patch))
}

pub(super) fn treatment_face_axis(tab: &Tab) -> Option<([f64; 3], [f64; 3])> {
    let (id, patch) = selected_solid_owner(tab)?;
    tab.preview.solids.get(id)?.treatment_drag_axis(patch?)
}

pub(super) fn selected_treatment(tab: &Tab) -> Option<&TreatmentPick> {
    let (id, patch) = selected_solid_owner(tab)?;
    let mesh = tab.preview.solids.get(id)?;
    Some(&mesh.patches.get(patch?)?.treatment)
}

pub fn picked_treatment<'a>(tab: &'a Tab, body: &str) -> Option<&'a str> {
    if selected_solid_owner(tab)?.0 != body {
        return None;
    }
    selected_treatment_face(tab)
}

pub(super) fn selected_treatment_face(tab: &Tab) -> Option<&str> {
    if let TreatmentPick::Step(binding) = selected_treatment(tab)? {
        Some(binding)
    } else {
        None
    }
}

pub(super) fn selected_straight_seams(tab: &Tab) -> Option<(&str, Vec<model::StraightSeam>)> {
    let selection = &tab.model_ui.selection;
    let (id, _) = selection.edges.first()?;
    if !current(tab)
        || selection.edges.len() > 64
        || !selection.bodies.is_empty()
        || !selection.faces.is_empty()
        || !selection.regions.is_empty()
        || selection.sketch.is_some()
        || tab.model_ui.hidden_bodies.contains(id)
    {
        return None;
    }
    let mut result = Vec::new();
    for (body, edge) in &selection.edges {
        let Edge::Seam(seam) = edge else {
            return None;
        };
        if body != id {
            return None;
        }
        result.push(straight_seam(tab, id, *seam)?.clone());
    }
    Some((id, result))
}

pub(super) fn straight_seam<'a>(
    tab: &'a Tab,
    id: &str,
    seam: usize,
) -> Option<&'a model::StraightSeam> {
    let mesh = tab.preview.solids.get(id)?;
    let mut matching = tab
        .preview
        .straight_seams
        .get(id)?
        .iter()
        .filter(|candidate| mesh.matches_straight_seam(seam, candidate));
    let found = matching.next()?;
    matching.next().is_none().then_some(found)
}

pub(super) fn box_edges(tab: &Tab) -> Option<(&str, Vec<model::BoxEdge>)> {
    let selection = &tab.model_ui.selection;
    let (id, _) = selection.edges.first()?;
    if !current(tab)
        || !selection.bodies.is_empty()
        || !selection.faces.is_empty()
        || !selection.regions.is_empty()
        || selection.sketch.is_some()
        || !tab.model_ui.box_bodies.contains(id)
        || tab.model_ui.hidden_bodies.contains(id)
        || selection.edges.iter().any(|(body, _)| body != id)
    {
        return None;
    }
    let edges = selection
        .edges
        .iter()
        .map(|(_, edge)| match edge {
            Edge::Box(edge) => Some(*edge),
            Edge::Seam(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((id, edges))
}

pub(super) fn has_edges(tab: &Tab, id: &str) -> bool {
    current(tab)
        && tab
            .model_ui
            .selection
            .edges
            .iter()
            .any(|(body, _)| body == id)
}

pub fn has_edge_accent(tab: &Tab, id: &str) -> bool {
    has_edges(tab, id)
        || (current(tab)
            && tab
                .model_ui
                .hovered_edge
                .as_ref()
                .is_some_and(|(body, _)| body == id))
}

pub(crate) fn edge_segments<'a>(
    tab: &'a Tab,
    id: &str,
    mesh: &'a crate::solid_mesh::Geometry,
) -> impl Iterator<Item = (Edge, u32)> + 'a {
    let is_box = tab.model_ui.box_bodies.contains(id);
    is_box
        .then(|| {
            mesh.box_edges()
                .map(|(edge, index, _)| (Edge::Box(edge), index))
        })
        .into_iter()
        .flatten()
        .chain(
            mesh.feature_edges
                .clone()
                .filter(move |_| !is_box)
                .map(|index| (Edge::Seam(mesh.seam_ids[index as usize]), index)),
        )
}

pub(crate) fn edge_accent(tab: &Tab, id: &str, edge: Edge) -> bool {
    current(tab)
        && (tab
            .model_ui
            .selection
            .edges
            .iter()
            .any(|(body, selected)| body == id && *selected == edge)
            || tab
                .model_ui
                .hovered_edge
                .as_ref()
                .is_some_and(|(body, hovered)| body == id && *hovered == edge))
}

pub(super) fn box_attachment(
    tab: &Tab,
    model: &model::Model,
) -> Option<(model::FaceAttachment, model::SketchPlane)> {
    if !current(tab) || !one_face_selected(tab) {
        return None;
    }
    let (id, patch) = tab.model_ui.selection.faces.first()?;
    if tab.model_ui.hidden_bodies.contains(id) {
        return None;
    }
    let feature = model.feature(id).filter(|f| f.has_box_faces())?;
    let named = tab.preview.solids.get(id)?.named_box_face(*patch)?;
    Some((
        model::FaceAttachment {
            target: feature.binding.clone(),
            face: named.face,
        },
        model::SketchPlane::from_face(named.face, named.center),
    ))
}

pub(super) fn one_face_selected(tab: &Tab) -> bool {
    tab.model_ui.selection.faces.len() == 1
        && tab.model_ui.selection.bodies.is_empty()
        && tab.model_ui.selection.regions.is_empty()
        && tab.model_ui.selection.edges.is_empty()
}

pub(super) struct ExtrudableFace {
    pub reference: String,
    pub anchor: [f64; 3],
    pub normal: [f64; 3],
    pub thickness: Option<f64>,
    pub edges: Vec<crate::solid_mesh::Segment>,
}

pub(super) fn face_selection(tab: &Tab) -> Option<&str> {
    let selection = &tab.model_ui.selection;
    let (body, _) = selection.faces.first()?;
    (current(tab)
        && selection.bodies.is_empty()
        && selection.regions.is_empty()
        && selection.edges.is_empty()
        && !tab.model_ui.hidden_bodies.contains(body)
        && selection.faces.iter().all(|(id, _)| id == body))
    .then_some(body.as_str())
}

pub(super) fn extrudable_solid_faces<'a>(
    tab: &Tab,
    model: &'a model::Model,
) -> Option<(&'a model::Feature, Vec<ExtrudableFace>)> {
    let body = face_selection(tab)?;
    let feature = model.feature(body)?;
    let mesh = tab.preview.solids.get(body)?;
    let faces = tab
        .model_ui
        .selection
        .faces
        .iter()
        .map(|(_, patch)| {
            solid_face(
                model,
                feature,
                mesh,
                *patch,
                tab.preview.sketch_walls.get(body).map(Vec::as_slice),
            )
        })
        .collect::<Option<_>>()?;
    Some((feature, faces))
}

pub(super) fn moveable_solid_faces<'a>(
    tab: &Tab,
    model: &'a model::Model,
    axis: Option<usize>,
) -> Option<(&'a model::Feature, Vec<ExtrudableFace>)> {
    let body = face_selection(tab)?;
    let feature = model.feature(body)?;
    let mesh = tab.preview.solids.get(body)?;
    let faces = tab
        .model_ui
        .selection
        .faces
        .iter()
        .map(|(_, patch)| {
            movable_face(
                model,
                feature,
                mesh,
                *patch,
                tab.preview.move_slots.get(body).map_or(&[], Vec::as_slice),
                axis,
            )
        })
        .collect::<Option<_>>()?;
    Some((feature, faces))
}

pub(super) fn movable_face(
    model: &model::Model,
    feature: &model::Feature,
    mesh: &crate::solid_mesh::Geometry,
    patch: usize,
    slots: &[model::MoveSlot],
    axis: Option<usize>,
) -> Option<ExtrudableFace> {
    let base = feature.move_face_base(model)?;
    let patch_info = mesh.patches.get(patch)?;
    let edges: Vec<_> = patch_info
        .edges
        .clone()
        .map(|i| mesh.edges[i as usize].segment)
        .collect();
    let mut candidates = slots.iter().filter_map(|slot| {
        let side = match &patch_info.rim_slot_handle {
            Some((drawing, side)) if &slot.drawing == drawing => Some(*side),
            Some(_) => return None,
            None if patch_info.rim => return None,
            None => None,
        };
        slot_face(slot, &edges, side)
    });
    if let Some((handle, anchor, normal)) = candidates.next() {
        if candidates.next().is_some() {
            return None;
        }
        return Some(ExtrudableFace {
            reference: handle.source(),
            anchor,
            normal,
            thickness: None,
            edges,
        });
    }
    // A lip blend can touch the top plane without being a cap. Until the
    // selected portion can name a slot wall, don't guess a resize axis.
    if patch_info.rim || matches!(patch_info.treatment, TreatmentPick::Ambiguous) {
        return None;
    }
    let face = mesh.named_finished_face(patch).or_else(|| {
        let options = mesh.rounded_extent_handles(patch);
        match axis {
            Some(axis) => {
                let mut matching = options
                    .into_iter()
                    .filter(|face| face.face.orientation().0 == axis);
                let face = matching.next()?;
                matching.next().is_none().then_some(face)
            }
            None if options.len() == 1 => options.first().copied(),
            None => None,
        }
    })?;
    if let model::Geometry::Extrude { sketch, .. } = &base.geometry {
        let sketch = model.sketch(sketch)?;
        let axis = face.face.orientation().0;
        if sketch.orientation.axes()[2][axis] == 0.
            && !sketch
                .drawings
                .iter()
                .any(|d| matches!(d, model::Drawing::Rectangle { .. }))
            && sketch
                .drawings
                .iter()
                .filter(|d| {
                    matches!(
                        d,
                        model::Drawing::Line {
                            construction: false,
                            ..
                        }
                    )
                })
                .count()
                != 4
        {
            return None;
        }
    }
    Some(ExtrudableFace {
        reference: model::MoveHandle::Face(face.face).source(),
        anchor: face.center,
        normal: face.face.normal().map(f64::from),
        thickness: Some(face.thickness),
        edges,
    })
}

fn slot_face(
    slot: &model::MoveSlot,
    edges: &[crate::solid_mesh::Segment],
    proven_side: Option<model::SlotSide>,
) -> Option<(model::MoveHandle, [f64; 3], [f64; 3])> {
    let [u, v, n] = slot.plane.axes();
    let mut height = [f64::INFINITY, f64::NEG_INFINITY];
    let [x, y] = slot.axis;
    let tolerance = 0.0001 + slot.radius * 0.006;
    let samples: Vec<_> = edges
        .iter()
        .flatten()
        .map(|point| {
            let p = point.map(f64::from);
            let z: f64 = (0..3).map(|i| (p[i] - slot.plane.origin[i]) * n[i]).sum();
            height = [height[0].min(z), height[1].max(z)];
            let [a, b] = slot.plane.local(p);
            let (a, b) = (a - slot.center[0], b - slot.center[1]);
            [a * x + b * y, b * x - a * y]
        })
        .collect();
    if height[1] - height[0] <= tolerance || samples.len() < 4 {
        return None;
    }
    use model::SlotSide::*;
    let (side, axis, offset) = [
        (Start, [-x, -y], slot.half + slot.radius),
        (End, [x, y], slot.half + slot.radius),
        (Left, [-y, x], slot.radius),
        (Right, [y, -x], slot.radius),
    ]
    .into_iter()
    .find(|(side, _, _)| {
        if let Some(proven_side) = proven_side {
            return *side == proven_side;
        }
        samples.iter().all(|&[a, b]| match side {
            Start | End => {
                let end = if *side == Start { -a } else { a };
                end >= slot.half - tolerance
                    && ((end - slot.half).hypot(b) - slot.radius).abs() <= tolerance
            }
            Left | Right => {
                let across = if *side == Left { b } else { -b };
                (across - slot.radius).abs() <= tolerance && a.abs() <= slot.half + tolerance
            }
        })
    })?;
    let on_plane = slot
        .plane
        .world(std::array::from_fn(|i| slot.center[i] + axis[i] * offset));
    let anchor = std::array::from_fn(|i| on_plane[i] + n[i] * (height[0] + height[1]) * 0.5);
    let sign = if slot.inner { -1. } else { 1. };
    let normal = std::array::from_fn(|i| sign * (u[i] * axis[0] + v[i] * axis[1]));
    Some((
        model::MoveHandle::Slot {
            drawing: slot.drawing.clone(),
            side,
        },
        anchor,
        normal,
    ))
}

pub(super) fn toggle_extrude_face(tab: &mut Tab, body: &str, patch: usize) {
    tab.model_ui.selection.toggle_face(body, patch);
}

pub(super) fn solid_face(
    model: &model::Model,
    feature: &model::Feature,
    mesh: &crate::solid_mesh::Geometry,
    patch: usize,
    walls: Option<&[model::SketchWall]>,
) -> Option<ExtrudableFace> {
    let named = if feature.uses_finished_cap(model) {
        mesh.named_finished_face(patch)
    } else if feature.has_box_faces() || (feature.has_extrusion_caps(model) && mesh.is_box()) {
        mesh.named_box_face(patch)
    } else if feature.has_extrusion_caps(model) {
        mesh.named_extrusion_cap(patch)
    } else {
        None
    };
    let (reference, anchor, normal, thickness) = if let Some(face) = named {
        (
            format!("face({:?})", face.face.name()),
            face.center,
            face.face.normal().map(f64::from),
            Some(face.thickness),
        )
    } else {
        let wall = walls?.iter().find(|wall| mesh.matches_wall(patch, wall))?;
        let anchor = std::array::from_fn(|i| (wall.corners[0][i] + wall.corners[2][i]) * 0.5);
        (
            format!("wall({:?})", wall.reference),
            anchor,
            wall.normal,
            None,
        )
    };
    let edges = mesh.patches[patch]
        .edges
        .clone()
        .map(|i| mesh.edges[i as usize].segment)
        .collect();
    Some(ExtrudableFace {
        reference,
        anchor,
        normal,
        thickness,
        edges,
    })
}

fn extrudable_sketch(tab: &Tab) -> Option<&str> {
    let selection = &tab.model_ui.selection;
    if !idle(tab)
        || !selection.bodies.is_empty()
        || !selection.faces.is_empty()
        || !selection.edges.is_empty()
    {
        return None;
    }
    let (id, _) = selection.regions.first()?;
    (!tab.model_ui.hidden_sketches.contains(id)
        && selection.regions.last().is_some_and(|(last, _)| last == id))
    .then_some(id)
}

pub(super) fn can_extrude_regions(tab: &Tab) -> bool {
    extrudable_sketch(tab).is_some()
}

pub(super) fn extrude_region_boundary(tab: &Tab) -> Result<(&str, model::face::Boundary), String> {
    let id = extrudable_sketch(tab).ok_or("Select regions from one sketch to extrude")?;
    let selected = tab
        .model_ui
        .selection
        .regions
        .iter()
        .map(|(_, region)| *region)
        .collect();
    let paths = sketch_faces::outline(tab, id)
        .and_then(|o| o.topology.as_ref())
        .ok_or("Sketch faces are not current")?
        .boundary(&selected)?;
    Ok((id, paths))
}

pub(super) fn extrude_regions(tab: &mut Tab, tx: &mut Tx) -> Result<(), String> {
    let (id, paths) = extrude_region_boundary(tab)?;
    let id = id.to_owned();
    extrude::start(tab, &id, Some(paths), tx)
}

pub(super) fn region_level(tab: &Tab, id: &str, face: usize) -> u32 {
    if !current(tab) {
        return 0;
    }
    if tab
        .model_ui
        .selection
        .regions
        .iter()
        .any(|(sketch, index)| sketch == id && *index == face)
    {
        2
    } else if idle(tab)
        && tab
            .model_ui
            .hovered_region
            .as_ref()
            .is_some_and(|(sketch, index)| sketch == id && *index == face)
    {
        1
    } else {
        0
    }
}

pub(super) fn outlined_regions<'a>(tab: &'a Tab, id: &'a str) -> impl Iterator<Item = usize> + 'a {
    let current = current(tab);
    let hover = tab
        .model_ui
        .hovered_region
        .as_ref()
        .filter(|(sketch, _)| sketch == id && idle(tab))
        .map(|(_, i)| *i);
    tab.model_ui
        .selection
        .regions
        .iter()
        .filter_map(move |(sketch, i)| (current && sketch == id).then_some(*i))
        .chain(hover.filter(|&i| region_level(tab, id, i) == 1))
}

pub fn hovered(tab: &Tab, id: &str) -> Option<usize> {
    if !idle(tab) {
        return None;
    }
    tab.model_ui
        .hovered_face
        .as_ref()
        .filter(|(body, _)| body == id)
        .map(|(_, patch)| *patch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_faces_and_whole_bodies_without_duplicates() {
        let mut selection = Selection::default();
        selection.press(Some(ViewportHit::Solid("a", Some(2))), false, false);
        selection.press(Some(ViewportHit::Solid("b", Some(1))), true, true);
        assert_eq!(selection.faces, vec![("a".into(), 2)]);
        assert_eq!(selection.bodies, BTreeSet::from(["b".into()]));
        assert_eq!(selection.single_item(), None);
        selection.press(Some(ViewportHit::Solid("a", Some(2))), true, true);
        assert!(selection.faces.is_empty());
        assert_eq!(selection.bodies.len(), 2);
        selection.press(Some(ViewportHit::Solid("a", Some(2))), true, false);
        assert!(selection.faces.is_empty());
        selection.press(None, false, false);
        assert!(selection.is_empty());
    }
}
