use super::*;
use crate::preview::Projection;

#[derive(Clone, Debug, Default)]
pub(super) struct Selection {
    sketch: Option<String>,
    bodies: BTreeSet<String>,
    faces: BTreeSet<(String, usize)>,
    edges: BTreeSet<(String, model::BoxEdge)>,
    regions: BTreeSet<(String, usize)>,
}

enum ViewportHit<'a> {
    Solid(&'a str, Option<usize>),
    Edge(&'a str, model::BoxEdge),
    Region(&'a str, usize),
}

impl Selection {
    pub(super) fn contains_item(&self, id: &str) -> bool {
        self.sketch.as_deref() == Some(id) || self.bodies.contains(id)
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

    pub(super) fn is_empty(&self) -> bool {
        self.sketch.is_none()
            && self.bodies.is_empty()
            && self.faces.is_empty()
            && self.edges.is_empty()
            && self.regions.is_empty()
    }

    fn add_body(&mut self, id: &str) {
        self.sketch = None;
        self.faces.retain(|(body, _)| body != id);
        self.edges.retain(|(body, _)| body != id);
        self.bodies.insert(id.into());
    }

    fn toggle_face(&mut self, id: &str, patch: usize) {
        if self.bodies.contains(id) {
            return;
        }
        self.sketch = None;
        let face = (id.to_owned(), patch);
        if !self.faces.remove(&face) {
            self.faces.insert(face);
        }
    }

    fn press(&mut self, hit: Option<ViewportHit<'_>>, shift: bool, double: bool) {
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
                    let key = (body.to_owned(), edge);
                    if !self.edges.remove(&key) {
                        self.edges.insert(key);
                    }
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
    let selection = std::mem::take(&mut tab.model_ui.selection);
    !selection.is_empty()
}

pub fn preview_replaced(tab: &mut Tab) {
    tab.model_ui.selection.faces.clear();
    tab.model_ui.selection.edges.clear();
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
}

pub fn idle(tab: &Tab) -> bool {
    current(tab)
        && !tab.model_ui.drawing
        && tab.model_ui.menu.is_none()
        && !tab.model_ui.split_open
        && tab.model_ui.solid_open.is_none()
        && !sketch_faces::is_picking(tab)
        && !placement::active(tab)
        && extrude::current(tab).is_none()
        && edge_treatment::current(tab).is_none()
}

fn front(tab: &Tab, ray: crate::solid_mesh::Ray) -> Option<(&str, crate::solid_mesh::Hit)> {
    let mut nearest = None;
    for (id, mesh) in &tab.preview.solids {
        if !tab.model_ui.hidden_bodies.contains(id)
            && let Some(hit) = mesh.hit(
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

fn edge_hit(tab: &Tab, projection: Projection, point: [f32; 2]) -> Option<ViewportHit<'_>> {
    let mut best = (25., f64::INFINITY);
    let mut picked = None;
    for id in &tab.model_ui.box_bodies {
        if tab.model_ui.hidden_bodies.contains(id) {
            continue;
        }
        let Some(mesh) = tab.preview.solids.get(id) else {
            continue;
        };
        for (edge, _, segment) in mesh.box_edges() {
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
            if distance > best.0 {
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
            if (distance, depth) >= best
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
    if let Some(edge) = edge_hit(tab, projection, point) {
        return Some(edge);
    }
    let ray = projection.ray(point);
    let (mut depth, mut hit) = front(tab, ray).map_or((f64::INFINITY, None), |(id, hit)| {
        (hit.depth, Some(ViewportHit::Solid(id, hit.patch)))
    });
    // A visible sketch region can win the pick, but not through a solid in front.
    // Prefer the solid when both lie at the same depth.
    for sketch in &tab.preview.outline {
        if tab.model_ui.hidden_sketches.contains(&sketch.id) {
            continue;
        }
        let Some(topology) = &sketch.topology else {
            continue;
        };
        let [x, y, z] = sketch.origin;
        let Some(t) = projection.plane_depth(ray, z) else {
            continue;
        };
        if t >= depth - 1e-6 {
            continue;
        }
        let local = [
            ray.origin[0] + t * ray.direction[0] - x,
            ray.origin[1] + t * ray.direction[1] - y,
        ];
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
    if !idle(tab) || count == 0 {
        return;
    }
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
    Some((id, selection.edges.iter().map(|(_, edge)| *edge).collect()))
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

pub fn edge_accent(tab: &Tab, id: &str, edge: model::BoxEdge) -> bool {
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

pub(super) fn one_face_selected(tab: &Tab) -> bool {
    tab.model_ui.selection.faces.len() == 1
        && tab.model_ui.selection.bodies.is_empty()
        && tab.model_ui.selection.regions.is_empty()
        && tab.model_ui.selection.edges.is_empty()
}

pub(super) fn box_face<'a>(
    tab: &Tab,
    model: &'a model::Model,
) -> Option<(&'a model::Feature, crate::solid_mesh::NamedFace)> {
    let selection = &tab.model_ui.selection;
    if !current(tab) || !one_face_selected(tab) {
        return None;
    }
    let (body, patch) = selection.faces.first()?;
    if tab.model_ui.hidden_bodies.contains(body) {
        return None;
    }
    let feature = model.feature(body).filter(|f| f.has_box_faces())?;
    Some((
        feature,
        tab.preview.solids.get(body)?.named_box_face(*patch)?,
    ))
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

pub(super) fn snap_sketch(tab: &Tab) -> Option<&str> {
    let selection = &tab.model_ui.selection;
    selection
        .sketch
        .as_deref()
        .or_else(|| extrudable_sketch(tab))
        .or_else(|| {
            if !selection.is_empty() {
                return None;
            }
            let mut visible = tab
                .preview
                .outline
                .iter()
                .filter(|outline| !tab.model_ui.hidden_sketches.contains(&outline.id));
            let first = visible.next()?;
            visible.next().is_none().then_some(first.id.as_str())
        })
}

pub(super) fn can_extrude_regions(tab: &Tab) -> bool {
    extrudable_sketch(tab).is_some()
}

pub(super) fn extrude_regions(tab: &mut Tab, tx: &mut Tx) -> Result<(), String> {
    let id = extrudable_sketch(tab)
        .ok_or("Select regions from one sketch to extrude")?
        .to_owned();
    let selected = tab
        .model_ui
        .selection
        .regions
        .iter()
        .map(|(_, region)| *region)
        .collect();
    let paths = sketch_faces::outline(tab, &id)
        .and_then(|o| o.topology.as_ref())
        .ok_or("Sketch faces are not current")?
        .boundary(&selected)?;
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
        assert_eq!(selection.faces, BTreeSet::from([("a".into(), 2)]));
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
