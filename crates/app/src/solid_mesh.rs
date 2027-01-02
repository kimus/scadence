//! View-only topology: weld for adjacency, keep the evaluated mesh unchanged.
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use scadence_openscad::model::{BoxEdge, BoxFace, SketchWall};
use scadence_viewport::Mesh;

mod cylinders;

pub type Point = [f64; 3];
pub type Segment = [[f32; 3]; 2];

fn vertex_key(p: [f32; 3]) -> [u32; 3] {
    p.map(|v| if v == 0. { 0 } else { v.to_bits() })
}

#[derive(Clone, Copy, Debug)]
pub struct SurfaceEdge {
    pub segment: Segment,
    pub normals: [[f32; 3]; 2],
}

#[derive(Debug)]
pub struct Geometry {
    pub order: Vec<usize>,
    pub edges: Vec<SurfaceEdge>,
    pub feature_edges: Range<u32>,
    pub seam_ids: Vec<usize>,
    pub patches: Vec<Patch>,
    pub smooth_normals: Option<Vec<[[f32; 3]; 3]>>,
    bounds: Option<Bounds>,
    tolerance: f64,
    triangle_patch: Vec<Option<usize>>,
    native_faces: BTreeMap<usize, String>,
    triangles: Vec<Triangle>,
    index: Vec<usize>,
    nodes: Vec<Node>,
}

#[derive(Debug)]
pub struct Patch {
    pub vertices: Range<u32>,
    pub edges: Range<u32>,
    pub selectable: bool,
    pub treatment: TreatmentPick,
    pub rim: bool,
    pub rim_slot_handle: Option<(String, scadence_openscad::model::SlotSide)>,
}

#[derive(Debug)]
pub enum TreatmentPick {
    Ordinary,
    Step(String),
    Ambiguous,
}

impl TreatmentPick {
    pub fn is_treated(&self) -> bool {
        !matches!(self, Self::Ordinary)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Witness {
    Ordinary,
    Step(usize, Option<(usize, scadence_openscad::model::SlotSide)>),
    Ambiguous,
}

impl Witness {
    fn join(self, next: Self) -> Self {
        match (self, next) {
            (Self::Ordinary, Self::Ordinary) => Self::Ordinary,
            (Self::Step(a, left), Self::Step(b, right)) if a == b => {
                Self::Step(a, if left == right { left } else { None })
            }
            _ => Self::Ambiguous,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct NamedFace {
    pub face: BoxFace,
    pub center: Point,
    pub thickness: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Point,
    pub direction: Point,
    pub minimum: f64,
}

#[derive(Clone, Copy, Debug)]
struct Triangle {
    points: [Point; 3],
    normal: Point,
    bounds: Bounds,
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    lo: Point,
    hi: Point,
}

#[derive(Debug)]
struct Node {
    bounds: Bounds,
    range: Range<usize>,
    split: Option<[usize; 2]>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub depth: f64,
    pub patch: Option<usize>,
}

const SMOOTH_COS: f64 = 0.94; // Ignore shallow seams on tessellated smooth surfaces.

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

fn dot(a: Point, b: Point) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

impl Bounds {
    fn point(p: Point) -> Self {
        Self { lo: p, hi: p }
    }

    fn include(self, other: Self) -> Self {
        Self {
            lo: std::array::from_fn(|i| self.lo[i].min(other.lo[i])),
            hi: std::array::from_fn(|i| self.hi[i].max(other.hi[i])),
        }
    }

    fn overlaps(self, other: Self) -> bool {
        (0..3).all(|axis| self.lo[axis] <= other.hi[axis] && self.hi[axis] >= other.lo[axis])
    }

    fn hits(self, ray: Ray, nearest: f64) -> bool {
        let mut start = ray.minimum;
        let mut end = nearest;
        for i in 0..3 {
            let o = ray.origin[i];
            let d = ray.direction[i];
            // Include boundary hits without treating a ray parallel to a slab as a division.
            let lo = self.lo[i] - 1e-8;
            let hi = self.hi[i] + 1e-8;
            if d.abs() < 1e-14 {
                if o < lo || o > hi {
                    return false;
                }
            } else {
                let a = (lo - o) / d;
                let b = (hi - o) / d;
                start = start.max(a.min(b));
                end = end.min(a.max(b));
                if end < start {
                    return false;
                }
            }
        }
        true
    }
}

impl Triangle {
    fn new(points: [Point; 3]) -> Self {
        let [a, b, c] = points;
        let normal = cross(sub(b, a), sub(c, a));
        let n = dot(normal, normal).sqrt();
        Self {
            points,
            normal: if n > 0. {
                normal.map(|v| v / n)
            } else {
                [0.; 3]
            },
            bounds: Bounds::point(a)
                .include(Bounds::point(b))
                .include(Bounds::point(c)),
        }
    }

    fn depth(self, ray: Ray) -> Option<f64> {
        let [a, b, c] = self.points;
        let ab = sub(b, a);
        let ac = sub(c, a);
        let p = cross(ray.direction, ac);
        let det = dot(ab, p);
        if det.abs() < 1e-14 {
            return None;
        }
        let t = sub(ray.origin, a);
        let u = dot(t, p) / det;
        if !(-1e-9..=1. + 1e-9).contains(&u) {
            return None;
        }
        let q = cross(t, ab);
        let v = dot(ray.direction, q) / det;
        (v >= -1e-9 && u + v <= 1. + 1e-9).then(|| dot(ac, q) / det)
    }
}

fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

struct Weld {
    tolerance: f64,
    buckets: BTreeMap<[i64; 3], Vec<usize>>,
    points: Vec<[f32; 3]>,
}

impl Weld {
    fn insert(&mut self, p: [f32; 3]) -> usize {
        let exact = p.map(f64::from);
        let cell = exact.map(|n| (n / self.tolerance).floor() as i64);
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let neighbor = [
                        cell[0].saturating_add(x),
                        cell[1].saturating_add(y),
                        cell[2].saturating_add(z),
                    ];
                    if let Some(&i) = self.buckets.get(&neighbor).and_then(|entries| {
                        entries.iter().find(|&&i| {
                            let delta = sub(exact, self.points[i].map(f64::from));
                            dot(delta, delta) <= self.tolerance * self.tolerance
                        })
                    }) {
                        return i;
                    }
                }
            }
        }
        let i = self.points.len();
        self.points.push(p);
        self.buckets.entry(cell).or_default().push(i);
        i
    }
}

fn smooth_normals(
    triangles: &[Triangle],
    planar: &[usize],
    adjacency: &BTreeMap<[usize; 2], Vec<usize>>,
    welded: &[usize],
    indices: &[u32],
    creases: &BTreeSet<[usize; 2]>,
    box_planes: &[bool],
) -> Option<Vec<[[f32; 3]; 3]>> {
    let shallow = |a: usize, b: usize| dot(triangles[a].normal, triangles[b].normal) >= SMOOTH_COS;
    if !adjacency.iter().any(|(edge, faces)| {
        !creases.contains(edge)
            && matches!(faces.as_slice(), &[a, b] if planar[a] != planar[b] && shallow(a,b))
    }) {
        return None;
    }
    let mut parents: Vec<_> = (0..indices.len()).collect();
    for (&edge, faces) in adjacency {
        let &[a, b] = faces.as_slice() else {
            continue;
        };
        if !shallow(a, b) || creases.contains(&edge) {
            continue;
        }
        for vertex in edge {
            let corner = |face| {
                (0..3)
                    .find(|j| welded[indices[face * 3 + j] as usize] == vertex)
                    .unwrap()
            };
            let a = root(&mut parents, a * 3 + corner(a));
            let b = root(&mut parents, b * 3 + corner(b));
            if a != b {
                parents[a.max(b)] = a.min(b);
            }
        }
    }
    let mut sums = vec![[0.; 3]; indices.len()];
    for (i, triangle) in triangles.iter().enumerate() {
        for j in 0..3 {
            let a = sub(triangle.points[(j + 1) % 3], triangle.points[j]);
            let b = sub(triangle.points[(j + 2) % 3], triangle.points[j]);
            let perpendicular = cross(a, b);
            let angle = dot(perpendicular, perpendicular).sqrt().atan2(dot(a, b));
            let sum = &mut sums[root(&mut parents, i * 3 + j)];
            for (n, normal) in sum.iter_mut().zip(triangle.normal) {
                *n += normal * angle;
            }
        }
    }
    // A tangent blend should meet an exterior flat face at the face normal, not tilt
    // the corners of its large triangles and interpolate that tilt across the plane.
    for (i, triangle) in triangles.iter().enumerate().filter(|(i, _)| box_planes[*i]) {
        for j in 0..3 {
            sums[root(&mut parents, i * 3 + j)] = triangle.normal;
        }
    }
    Some(
        triangles
            .iter()
            .enumerate()
            .map(|(i, triangle)| {
                std::array::from_fn(|j| {
                    if box_planes[i] {
                        return triangle.normal.map(|n| n as f32);
                    }
                    let sum = sums[root(&mut parents, i * 3 + j)];
                    let len = dot(sum, sum).sqrt();
                    if len > 0. {
                        sum.map(|n| (n / len) as f32)
                    } else {
                        triangle.normal.map(|n| n as f32)
                    }
                })
            })
            .collect(),
    )
}

fn witnesses_crease(
    edge: [Point; 2],
    outward: [Point; 2],
    segment: [Point; 2],
    normals: [Point; 2],
    tolerance: f64,
) -> bool {
    let aligned = |a, b| dot(a, b) > 1. - 1e-6;
    if !(aligned(normals[0], outward[0]) && aligned(normals[1], outward[1])
        || aligned(normals[0], outward[1]) && aligned(normals[1], outward[0]))
    {
        return false;
    }
    let [a, b] = edge;
    let d = sub(b, a);
    let len = dot(d, d).sqrt();
    if len <= tolerance {
        return false;
    }
    let axis = d.map(|x| x / len);
    segment.into_iter().all(|p| {
        let v = sub(p, a);
        let t = dot(v, axis);
        (-tolerance..=len + tolerance).contains(&t)
            && (0..3).all(|i| (v[i] - axis[i] * t).abs() <= tolerance)
    })
}

fn on_box_plane(triangle: Triangle, bounds: Option<Bounds>, tolerance: f64) -> bool {
    bounds.is_some_and(|b| {
        BoxFace::ALL.into_iter().any(|face| {
            let (axis, sign) = face.orientation();
            let plane = if sign < 0 { b.lo[axis] } else { b.hi[axis] };
            dot(triangle.normal, face.normal().map(f64::from)) > 1. - 1e-10
                && (triangle.points[0][axis] - plane).abs() <= tolerance
        })
    })
}

impl Geometry {
    #[cfg(feature = "solidcraft")]
    pub(crate) fn aabb(&self) -> Option<([f64; 3], [f64; 3])> {
        self.bounds.map(|bounds| (bounds.lo, bounds.hi))
    }

    #[cfg(test)]
    pub fn new(mesh: &Mesh, filleted_box: bool, finished_cap: bool) -> Self {
        Self::with_treatments(mesh, filleted_box, finished_cap, &[], &[], &[])
    }

    pub fn with_treatments(
        mesh: &Mesh,
        filleted_box: bool,
        finished_cap: bool,
        treatments: &[crate::render::TreatmentSurface],
        slots: &[scadence_openscad::model::MoveSlot],
        walls: &[SketchWall],
    ) -> Self {
        let bounds = mesh
            .positions
            .iter()
            .map(|p| Bounds::point(p.map(f64::from)))
            .reduce(Bounds::include);
        let span = bounds.map_or(1., |b| sub(b.hi, b.lo).into_iter().fold(0., f64::max));
        let tolerance = (span * 1e-7).clamp(1e-8, 1e-3);
        let mut weld = Weld {
            tolerance,
            buckets: BTreeMap::new(),
            points: vec![],
        };
        let vertices: Vec<_> = mesh.positions.iter().map(|p| weld.insert(*p)).collect();
        let triangles: Vec<_> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|ids| Triangle::new(ids.map(|i| mesh.positions[i as usize].map(f64::from))))
            .collect();
        let mut adjacency = BTreeMap::<[usize; 2], Vec<usize>>::new();
        for (i, &ids) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = ids.map(|j| vertices[j as usize]);
            for mut edge in [[a, b], [b, c], [c, a]] {
                if edge[0] == edge[1] {
                    continue;
                }
                edge.sort_unstable();
                adjacency.entry(edge).or_default().push(i);
            }
        }
        let mut parents: Vec<_> = (0..triangles.len()).collect();
        for faces in adjacency.values() {
            if let &[a, b] = faces.as_slice() {
                let p = triangles[a];
                let q = triangles[b];
                if dot(p.normal, q.normal) > 1. - 1e-10
                    && q.points
                        .iter()
                        .all(|&point| dot(sub(point, p.points[0]), p.normal).abs() <= tolerance)
                {
                    let a = root(&mut parents, a);
                    let b = root(&mut parents, b);
                    if a != b {
                        parents[a.max(b)] = a.min(b);
                    }
                }
            }
        }
        let planar: Vec<_> = (0..triangles.len())
            .map(|i| root(&mut parents, i))
            .collect();
        // A shallow angle alone cannot distinguish a real corner from faceting.
        // Confirm shallow straight creases against both source-backed walls.
        let shallow_corners: Vec<_> = walls
            .iter()
            .zip(walls.iter().cycle().skip(1))
            .filter(|(a, b)| dot(a.normal, b.normal) >= SMOOTH_COS)
            .map(|(a, b)| ([a.corners[1], a.corners[2]], [a.normal, b.normal]))
            .collect();
        let creases: BTreeSet<_> = if shallow_corners.is_empty() {
            BTreeSet::new()
        } else {
            adjacency
                .iter()
                .filter_map(|(&edge, faces)| {
                    let &[a, b] = faces.as_slice() else {
                        return None;
                    };
                    let normals = [triangles[a].normal, triangles[b].normal];
                    (planar[a] != planar[b]
                        && dot(normals[0], normals[1]) >= SMOOTH_COS
                        && shallow_corners.iter().any(|&(corner, outward)| {
                            witnesses_crease(
                                corner,
                                outward,
                                edge.map(|i| weld.points[i].map(f64::from)),
                                normals,
                                tolerance,
                            )
                        }))
                    .then_some(edge)
                })
                .collect()
        };
        let box_planes: Vec<_> = triangles
            .iter()
            .map(|&triangle| on_box_plane(triangle, bounds, tolerance))
            .collect();
        let smooth_normals = smooth_normals(
            &triangles,
            &planar,
            &adjacency,
            &vertices,
            &mesh.indices,
            &creases,
            &box_planes,
        );
        let curved = cylinders::groups(
            &triangles,
            &planar,
            &adjacency,
            &weld.points,
            tolerance,
            &mut parents,
        );
        // On a modeled fillet, smooth components between the box planes and edge
        // cylinders are corner blends, not independent triangle faces.
        let mut rounded = curved.clone();
        if filleted_box {
            let is_corner = |i: usize| !curved[planar[i]] && !box_planes[i];
            for (edge, faces) in &adjacency {
                if let &[a, b] = faces.as_slice()
                    && !creases.contains(edge)
                    && is_corner(a)
                    && is_corner(b)
                    && dot(triangles[a].normal, triangles[b].normal) >= SMOOTH_COS
                {
                    let (u, v) = (root(&mut parents, a), root(&mut parents, b));
                    parents[u.max(v)] = u.min(v);
                    rounded[planar[a]] = true;
                    rounded[planar[b]] = true;
                }
            }
        }
        // Track the source of each face without mistaking a triangulation band
        // for its own treatment. Keep pre-existing analytic cylinders/corners
        // separate; a named slot also retains each of its width/length handles.
        let views: Vec<_> = treatments
            .iter()
            .map(|view| {
                let slot = view.slot_drawing.as_ref().and_then(|drawing| {
                    let mut matches = slots
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| &s.drawing == drawing);
                    matches.next().filter(|_| matches.next().is_none())
                });
                (view, slot)
            })
            .collect();
        let witnesses = if views.is_empty() {
            Vec::new()
        } else {
            let roots: Vec<_> = (0..triangles.len())
                .map(|i| root(&mut parents, i))
                .collect();
            let mut owners = BTreeMap::<usize, Witness>::new();
            for (i, &triangle) in triangles.iter().enumerate() {
                let mut hits = views.iter().enumerate().filter(|(_, (view, _))| {
                    newly_formed(triangle, &view.before, &view.after, tolerance)
                });
                let source = match (hits.next(), hits.next()) {
                    (None, _) => Witness::Ordinary,
                    (Some((index, (_, slot))), None) => Witness::Step(
                        index,
                        slot.map(|(i, slot)| (i, rim_slot_side(slot, triangle))),
                    ),
                    _ => Witness::Ambiguous,
                };
                owners
                    .entry(roots[i])
                    .and_modify(|saved| *saved = saved.join(source))
                    .or_insert(source);
            }
            let sources: Vec<_> = roots.iter().map(|i| owners[i]).collect();
            for faces in adjacency.values() {
                if let &[a, b] = faces.as_slice()
                    && let Witness::Step(_, slot) = sources[a]
                    && sources[a] == sources[b]
                    && (slot.is_some() || !rounded[planar[a]] && !rounded[planar[b]])
                    && dot(triangles[a].normal, triangles[b].normal) > 0.8
                {
                    let (u, v) = (root(&mut parents, a), root(&mut parents, b));
                    parents[u.max(v)] = u.min(v);
                }
            }
            sources
        };
        let mut groups = BTreeMap::<usize, Vec<usize>>::new();
        for i in 0..triangles.len() {
            groups.entry(root(&mut parents, i)).or_default().push(i);
        }
        let mut triangle_patch = vec![None; triangles.len()];
        let mut order = Vec::with_capacity(triangles.len());
        let mut patches = vec![];
        let mut rounded_patches = vec![];
        for group in groups.into_values() {
            let (treatment, rim, rim_slot_handle) = match witnesses
                .get(group[0])
                .copied()
                .unwrap_or(Witness::Ordinary)
            {
                Witness::Ordinary => (TreatmentPick::Ordinary, false, None),
                Witness::Ambiguous => (TreatmentPick::Ambiguous, false, None),
                Witness::Step(index, slot) => {
                    let view = &treatments[index];
                    (
                        TreatmentPick::Step(view.binding.clone()),
                        view.rim,
                        slot.map(|(i, side)| (slots[i].drawing.clone(), side)),
                    )
                }
            };
            rounded_patches
                .push(treatment.is_treated() || group.iter().any(|&i| rounded[planar[i]]));
            for &i in &group {
                triangle_patch[i] = Some(patches.len());
            }
            let first = (order.len() * 3) as u32;
            order.extend(group);
            patches.push(Patch {
                vertices: first..(order.len() * 3) as u32,
                edges: 0..0,
                selectable: true,
                treatment,
                rim,
                rim_slot_handle,
            });
        }
        let mut edges = Vec::new();
        let mut seam_parents = Vec::new();
        let mut seam_ends = BTreeMap::new();
        let mut boundaries = vec![Vec::<SurfaceEdge>::new(); patches.len()];
        for (edge, faces) in adjacency {
            let boundary = SurfaceEdge {
                segment: edge.map(|key| weld.points[key]),
                normals: std::array::from_fn(|i| {
                    faces
                        .get(i)
                        .map_or([0.; 3], |&id| triangles[id].normal.map(|n| n as f32))
                }),
            };
            let is_crease = match faces.as_slice() {
                &[a, b] => {
                    if triangle_patch[a] == triangle_patch[b] {
                        continue;
                    }
                    creases.contains(&edge)
                        || dot(triangles[a].normal, triangles[b].normal) < SMOOTH_COS
                }
                _ => true,
            };
            let transition = !is_crease
                && faces
                    .iter()
                    .any(|&i| rounded_patches[triangle_patch[i].unwrap()]);
            if is_crease || transition {
                let index = edges.len();
                edges.push(boundary);
                seam_parents.push(index);
                if let &[a, b] = faces.as_slice() {
                    let mut pair = [triangle_patch[a].unwrap(), triangle_patch[b].unwrap()];
                    pair.sort_unstable();
                    for vertex in edge {
                        if let Some(other) = seam_ends.insert((pair, vertex), index) {
                            let a = root(&mut seam_parents, index);
                            let b = root(&mut seam_parents, other);
                            seam_parents[a] = b;
                        }
                    }
                }
            }
            for i in faces {
                let patch = triangle_patch[i].unwrap();
                boundaries[patch].push(boundary);
                // An unidentified shallow seam alone doesn't establish a CAD face.
                patches[patch].selectable &= is_crease || transition;
            }
        }
        let feature_edges = 0..edges.len() as u32;
        for ((patch, boundary), round) in patches.iter_mut().zip(boundaries).zip(rounded_patches) {
            let first = edges.len() as u32;
            if round {
                patch.selectable = true;
            } else if filleted_box || finished_cap {
                let triangle = triangles[order[patch.vertices.start as usize / 3]];
                let exterior_plane = on_box_plane(triangle, bounds, tolerance);
                if filleted_box {
                    patch.selectable = exterior_plane;
                } else if exterior_plane {
                    // An outer planar face remains selectable at a shallow fillet tangent.
                    patch.selectable = true;
                }
            }
            patch.selectable &= !boundary.is_empty();
            if patch.selectable {
                edges.extend(boundary);
            }
            patch.edges = first..edges.len() as u32;
        }
        let mut index: Vec<_> = (0..triangles.len()).collect();
        let mut nodes = vec![];
        if !index.is_empty() {
            build_index(&triangles, &mut index, 0, &mut nodes);
        }
        Self {
            order,
            edges,
            feature_edges,
            seam_ids: (0..seam_parents.len())
                .map(|i| root(&mut seam_parents, i))
                .collect(),
            patches,
            smooth_normals,
            bounds,
            tolerance,
            triangle_patch,
            native_faces: BTreeMap::new(),
            triangles,
            index,
            nodes,
        }
    }

    pub fn top_rim_from(
        &self,
        seams: &std::collections::BTreeSet<usize>,
    ) -> Option<std::collections::BTreeSet<usize>> {
        self.rim_from_on(BoxFace::Top, seams)
    }

    pub fn rim_from_on(
        &self,
        face: BoxFace,
        seams: &std::collections::BTreeSet<usize>,
    ) -> Option<std::collections::BTreeSet<usize>> {
        let bounds = self.bounds?;
        let (axis, sign) = face.orientation();
        let plane = if sign < 0 {
            bounds.lo[axis]
        } else {
            bounds.hi[axis]
        };
        let first = *seams.first()?;
        let mut incident = BTreeMap::<_, Vec<usize>>::new();
        let top_points = |i: usize| {
            let segment = self.edges[i].segment;
            segment
                .iter()
                .all(|p| (f64::from(p[axis]) - plane).abs() <= self.tolerance)
                .then(|| segment.map(vertex_key))
        };
        let mut start = None;
        for (i, &seam) in self.seam_ids.iter().enumerate() {
            if let Some(points) = top_points(i) {
                for p in points {
                    incident.entry(p).or_default().push(i);
                }
                if seam == first {
                    start = Some(i);
                }
            }
        }
        let mut pending = vec![start?];
        let mut visited = vec![false; self.seam_ids.len()];
        let mut rim = std::collections::BTreeSet::new();
        while let Some(i) = pending.pop() {
            if std::mem::replace(&mut visited[i], true) {
                continue;
            }
            rim.insert(self.seam_ids[i]);
            for p in top_points(i)? {
                if incident[&p].len() != 2 {
                    return None;
                }
                pending.extend(&incident[&p]);
            }
        }
        seams.is_subset(&rim).then_some(rim)
    }

    pub(crate) fn planar_rim_edges(
        &self,
        mesh: &Mesh,
        reference: scadence_openscad::model::PlanarRim,
    ) -> Option<Vec<Vec<Segment>>> {
        let bounds = self.bounds?;
        let (axis, sign) = reference.face.orientation();
        let plane = if sign < 0 {
            bounds.lo[axis]
        } else {
            bounds.hi[axis]
        };
        let mut candidates: std::collections::BTreeSet<_> = self
            .seam_ids
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                self.edges[*index]
                    .segment
                    .iter()
                    .all(|p| (f64::from(p[axis]) - plane).abs() <= self.tolerance)
            })
            .map(|(_, &id)| id)
            .collect();
        while let Some(seed) = candidates.pop_first() {
            let Some(seams) =
                self.rim_from_on(reference.face, &std::collections::BTreeSet::from([seed]))
            else {
                continue;
            };
            candidates.retain(|id| !seams.contains(id));
            if reference.matches(mesh, &self.seam_segments(&seams).0) {
                let mut groups = BTreeMap::<_, Vec<Segment>>::new();
                for (index, &id) in self.seam_ids.iter().enumerate() {
                    if seams.contains(&id) {
                        groups
                            .entry(id)
                            .or_default()
                            .push(self.edges[index].segment);
                    }
                }
                return Some(groups.into_values().collect());
            }
        }
        None
    }

    pub fn matches_straight_seam(
        &self,
        id: usize,
        seam: &scadence_openscad::model::StraightSeam,
    ) -> bool {
        let [a, b] = seam.ends;
        let along = sub(b, a);
        let span = dot(along, along).sqrt();
        let direction = along.map(|v| v / span);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for (i, _) in self
            .seam_ids
            .iter()
            .enumerate()
            .filter(|(_, group)| **group == id)
        {
            for p in self.edges[i].segment.map(|p| p.map(f64::from)) {
                let from = sub(p, a);
                let t = dot(from, direction);
                if (0..3).any(|axis| (from[axis] - t * direction[axis]).abs() > self.tolerance) {
                    return false;
                }
                lo = lo.min(t);
                hi = hi.max(t);
            }
        }
        lo.abs() <= self.tolerance && (hi - span).abs() <= self.tolerance
    }

    pub fn opening_seams(
        &self,
        slot: &scadence_openscad::model::SlotRim,
    ) -> Option<std::collections::BTreeSet<usize>> {
        let mut matches = BTreeMap::<usize, bool>::new();
        for (i, &id) in self.seam_ids.iter().enumerate() {
            let yes = matches.entry(id).or_insert(true);
            *yes &= self.edges[i]
                .segment
                .iter()
                .all(|p| slot.on_lip(p.map(f64::from), self.tolerance));
        }
        let matches = matches
            .into_iter()
            .filter_map(|(id, yes)| yes.then_some(id))
            .collect();
        (self.top_rim_from(&matches)? == matches).then_some(matches)
    }

    pub(crate) fn opening_segments(
        &self,
        slot: &scadence_openscad::model::SlotRim,
        end: Option<scadence_openscad::model::SlotEnd>,
    ) -> Vec<Segment> {
        let range = self.feature_edges.clone();
        self.edges[range.start as usize..range.end as usize]
            .iter()
            .map(|edge| edge.segment)
            .filter(|edge| slot.contains_edge(end, edge.map(|p| p.map(f64::from)), self.tolerance))
            .collect()
    }

    pub fn seam_segments(
        &self,
        seams: &std::collections::BTreeSet<usize>,
    ) -> (Vec<[Point; 2]>, f64) {
        let segments = self
            .seam_ids
            .iter()
            .enumerate()
            .filter(|(_, seam)| seams.contains(seam))
            .map(|(i, _)| self.edges[i].segment.map(|p| p.map(f64::from)))
            .collect();
        (segments, self.tolerance)
    }

    pub fn covers_top_outer_rim(&self, seams: &std::collections::BTreeSet<usize>) -> bool {
        let Some(bounds) = self.bounds else {
            return false;
        };
        let mut neighbors = BTreeMap::<_, Vec<_>>::new();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (i, &seam) in self.seam_ids.iter().enumerate() {
            if !seams.contains(&seam) {
                continue;
            }
            let segment = self.edges[i].segment;
            for p in segment.map(|p| p.map(f64::from)) {
                if (p[2] - bounds.hi[2]).abs() > self.tolerance {
                    return false;
                }
                for j in 0..2 {
                    lo[j] = lo[j].min(p[j]);
                    hi[j] = hi[j].max(p[j]);
                }
            }
            let [a, b] = segment.map(vertex_key);
            neighbors.entry(a).or_default().push(b);
            neighbors.entry(b).or_default().push(a);
        }
        let Some((&start, _)) = neighbors.first_key_value() else {
            return false;
        };
        if neighbors.values().any(|adj| adj.len() != 2)
            || (0..2).any(|i| {
                (lo[i] - bounds.lo[i]).abs() > self.tolerance
                    || (hi[i] - bounds.hi[i]).abs() > self.tolerance
            })
        {
            return false;
        }
        let (mut prev, mut current) = (start, neighbors[&start][0]);
        let mut vertices = 1;
        while current != start && vertices < neighbors.len() {
            let from = prev;
            prev = current;
            let [a, b] = neighbors[&current].as_slice() else {
                unreachable!()
            };
            current = if *a == from { *b } else { *a };
            vertices += 1;
        }
        if current != start || vertices != neighbors.len() {
            return false;
        }
        // A cut that opens onto the outside is not the original rounded perimeter.
        let points = neighbors
            .keys()
            .map(|p| p.map(|b| f64::from(f32::from_bits(b))));
        let radius = points
            .clone()
            .filter(|p| (p[0] - lo[0]).abs() <= self.tolerance)
            .map(|p| p[1] - lo[1])
            .fold(f64::INFINITY, f64::min);
        radius > self.tolerance
            && radius * 2. < (hi[0] - lo[0]).min(hi[1] - lo[1])
            && points.into_iter().all(|p| {
                let a = p[0] - p[0].clamp(lo[0] + radius, hi[0] - radius);
                let b = p[1] - p[1].clamp(lo[1] + radius, hi[1] - radius);
                (a.hypot(b) - radius).abs() <= self.tolerance + radius * 0.002
            })
    }

    pub fn box_size(&self) -> Option<Point> {
        self.bounds.map(|b| sub(b.hi, b.lo))
    }

    /// Call only for bodies described by box-shaped features. Multiple crease segments
    /// on the same pair of bounding planes share one name.
    pub fn box_edges(&self) -> impl Iterator<Item = (BoxEdge, u32, Segment)> + '_ {
        self.feature_edges.clone().filter_map(|index| {
            let b = self.bounds?;
            let segment = self.edges[index as usize].segment;
            let mut faces = BoxFace::ALL.into_iter().filter(|face| {
                let (axis, sign) = face.orientation();
                let plane = if sign < 0 { b.lo[axis] } else { b.hi[axis] };
                segment
                    .iter()
                    .all(|p| (f64::from(p[axis]) - plane).abs() <= self.tolerance)
            });
            let edge = BoxEdge::new(faces.next()?, faces.next()?)?;
            faces.next().is_none().then_some((edge, index, segment))
        })
    }

    pub fn matches_wall(&self, index: usize, wall: &scadence_openscad::model::SketchWall) -> bool {
        let Some(patch) = self.patches.get(index).filter(|p| p.selectable) else {
            return false;
        };
        let [a, b, _, d] = wall.corners;
        let u = sub(b, a);
        let v = sub(d, a);
        let width = dot(u, u).sqrt();
        let height = dot(v, v).sqrt();
        let tolerance = self.tolerance.max(width.max(height) * 1e-6);
        let triangles =
            &self.order[patch.vertices.start as usize / 3..patch.vertices.end as usize / 3];
        let mut area = 0.;
        for &i in triangles {
            let tri = &self.triangles[i];
            if dot(tri.normal, wall.normal) < 1. - 1e-7 {
                return false;
            }
            for p in tri.points {
                let relative = sub(p, a);
                let x = dot(relative, u) / width;
                let y = dot(relative, v) / height;
                if dot(relative, wall.normal).abs() > tolerance
                    || !(-tolerance..=width + tolerance).contains(&x)
                    || !(-tolerance..=height + tolerance).contains(&y)
                {
                    return false;
                }
            }
            let [a, b, c] = tri.points;
            let n = cross(sub(b, a), sub(c, a));
            area += dot(n, n).sqrt() * 0.5;
        }
        (area - width * height).abs() <= width * height * 1e-5
    }

    /// A patch is identifiable only if all of its triangles name the same exact face.
    pub fn bind_native_faces(&mut self, names: &[String]) {
        for (index, patch) in self
            .patches
            .iter()
            .enumerate()
            .filter(|(_, patch)| patch.selectable)
        {
            let triangles =
                &self.order[patch.vertices.start as usize / 3..patch.vertices.end as usize / 3];
            if let Some(name) = triangles.first().and_then(|triangle| names.get(*triangle))
                && triangles
                    .iter()
                    .all(|triangle| names.get(*triangle) == Some(name))
            {
                self.native_faces.insert(index, name.clone());
            }
        }
    }

    pub fn native_face(&self, patch: usize) -> Option<&str> {
        self.native_faces.get(&patch).map(String::as_str)
    }

    pub fn patch_for_native_face(&self, name: &str) -> Option<usize> {
        let mut matches = self
            .native_faces
            .iter()
            .filter(|(_, candidate)| *candidate == name);
        let (&patch, _) = matches.next()?;
        matches.next().is_none().then_some(patch)
    }

    /// Call only for a body whose source describes an axis-aligned box.
    pub fn named_box_face(&self, index: usize) -> Option<NamedFace> {
        self.named_face(index, false, false)
    }

    pub fn is_box(&self) -> bool {
        self.patches.len() == BoxFace::ALL.len()
            && (0..self.patches.len()).all(|i| self.named_box_face(i).is_some())
    }

    /// The chosen patch must be the whole cap, not one island of a disconnected extrusion.
    pub fn named_extrusion_cap(&self, index: usize) -> Option<NamedFace> {
        self.named_face(index, true, false)
    }

    /// Finishing can inset any outer face from the full body bounds.
    pub fn named_finished_face(&self, index: usize) -> Option<NamedFace> {
        self.named_face(index, true, true)
    }

    fn named_face(&self, index: usize, cap: bool, allow_inset: bool) -> Option<NamedFace> {
        let patch = self.patches.get(index).filter(|p| p.selectable)?;
        let triangles =
            &self.order[patch.vertices.start as usize / 3..patch.vertices.end as usize / 3];
        let normal = self.triangles[*triangles.first()?].normal;
        let face = BoxFace::ALL
            .into_iter()
            .find(|f| dot(normal, f.normal().map(f64::from)) > 1. - 1e-8)?;
        if cap && !allow_inset && !matches!(face, BoxFace::Top | BoxFace::Bottom) {
            return None;
        }
        let (axis, sign) = face.orientation();
        let body = self.nodes.first()?.bounds;
        let plane = if sign > 0 {
            body.hi[axis]
        } else {
            body.lo[axis]
        };
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let tolerance = (body
            .lo
            .into_iter()
            .chain(body.hi)
            .map(f64::abs)
            .fold(1., f64::max))
            * 1e-6;
        if cap
            && self.patches.iter().enumerate().any(|(i, patch)| {
                if i == index || patch.vertices.is_empty() {
                    return false;
                }
                let triangle = self.triangles[self.order[patch.vertices.start as usize / 3]];
                dot(normal, triangle.normal) > 1. - 1e-8
                    && (!allow_inset || (triangle.points[0][axis] - plane).abs() <= tolerance)
            })
        {
            return None;
        }
        let bounds = triangles
            .iter()
            .map(|&i| self.triangles[i].bounds)
            .reduce(Bounds::include)?;
        if (bounds.lo[axis] - plane).abs() > tolerance
            || (bounds.hi[axis] - plane).abs() > tolerance
            || (!allow_inset
                && [u, v].into_iter().any(|i| {
                    (bounds.lo[i] - body.lo[i]).abs() > tolerance
                        || (bounds.hi[i] - body.hi[i]).abs() > tolerance
                }))
        {
            return None;
        }
        let area = (body.hi[u] - body.lo[u]) * (body.hi[v] - body.lo[v]);
        let picked_area = triangles
            .iter()
            .map(|&i| {
                let [a, b, c] = self.triangles[i].points;
                let n = cross(sub(b, a), sub(c, a));
                dot(n, n).sqrt() * 0.5
            })
            .sum::<f64>();
        if area <= 0. || (!cap && (picked_area - area).abs() > area * 1e-5) {
            return None;
        }
        let center_bounds = if allow_inset { bounds } else { body };
        let mut center = std::array::from_fn(|i| (center_bounds.lo[i] + center_bounds.hi[i]) * 0.5);
        center[axis] = plane;
        if cap {
            let mut from = center;
            from[axis] += f64::from(sign);
            let ray = Ray {
                origin: from,
                direction: face.normal().map(|n| -f64::from(n)),
                minimum: 0.,
            };
            if !self
                .hit(ray, f64::INFINITY)
                .is_some_and(|hit| hit.patch == Some(index))
            {
                let [a, b, c] = self.triangles[triangles[0]].points;
                center = std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.);
            }
        }
        Some(NamedFace {
            face,
            center,
            thickness: body.hi[axis] - body.lo[axis],
        })
    }

    /// An outside blend can reach more than one extent. Only offer axes whose
    /// exterior plane and outward normal are both witnessed on this patch.
    pub fn rounded_extent_handles(&self, index: usize) -> Vec<NamedFace> {
        let Some(patch) = self.patches.get(index).filter(|p| p.selectable) else {
            return Vec::new();
        };
        let Some(body) = self.nodes.first().map(|n| n.bounds) else {
            return Vec::new();
        };
        let tris = &self.order[patch.vertices.start as usize / 3..patch.vertices.end as usize / 3];
        let Some(bounds) = tris
            .iter()
            .map(|&i| self.triangles[i].bounds)
            .reduce(Bounds::include)
        else {
            return Vec::new();
        };
        let tolerance = self.tolerance * 2.;
        let center = std::array::from_fn(|i| (bounds.lo[i] + bounds.hi[i]) * 0.5);
        BoxFace::ALL
            .into_iter()
            .filter_map(|face| {
                let (axis, sign) = face.orientation();
                let on_limit = if sign > 0 {
                    (body.hi[axis] - bounds.hi[axis]).abs() <= tolerance
                } else {
                    (body.lo[axis] - bounds.lo[axis]).abs() <= tolerance
                };
                (on_limit
                    && tris
                        .iter()
                        .any(|&i| self.triangles[i].normal[axis] * f64::from(sign) > 0.15))
                .then_some(NamedFace {
                    face,
                    center,
                    thickness: body.hi[axis] - body.lo[axis],
                })
            })
            .collect()
    }

    pub fn treatment_patches<'a>(&'a self, binding: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.patches
            .iter()
            .enumerate()
            .filter_map(move |(i, patch)| {
                matches!(&patch.treatment, TreatmentPick::Step(name) if name == binding)
                    .then_some(i)
            })
    }

    pub fn treatment_drag_axis(&self, patch: usize) -> Option<(Point, Point)> {
        let patch = self.patches.get(patch)?;
        let TreatmentPick::Step(_) = &patch.treatment else {
            return None;
        };
        let triangles =
            &self.order[patch.vertices.start as usize / 3..patch.vertices.end as usize / 3];
        let center = |i: usize| {
            let [a, b, c] = self.triangles[i].points;
            std::array::from_fn(|j| (a[j] + b[j] + c[j]) / 3.)
        };
        let mean = std::array::from_fn(|j| {
            triangles.iter().map(|&i| center(i)[j]).sum::<f64>() / triangles.len() as f64
        });
        let &i = triangles.iter().min_by(|&&a, &&b| {
            let a = sub(center(a), mean);
            let b = sub(center(b), mean);
            dot(a, a).total_cmp(&dot(b, b))
        })?;
        Some((center(i), self.triangles[i].normal.map(|n| -n)))
    }

    pub fn hit(&self, ray: Ray, nearest: f64) -> Option<Hit> {
        let (i, depth) = nearest_triangle(
            &self.triangles,
            &self.index,
            &self.nodes,
            ray,
            nearest,
            None,
        )?;
        Some(Hit {
            depth,
            patch: self.triangle_patch[i].filter(|&p| self.patches[p].selectable),
        })
    }
}

fn rim_slot_side(
    slot: &scadence_openscad::model::MoveSlot,
    triangle: Triangle,
) -> scadence_openscad::model::SlotSide {
    use scadence_openscad::model::SlotSide::*;
    let center = std::array::from_fn(|i| triangle.points.iter().map(|p| p[i]).sum::<f64>() / 3.);
    let point = slot.plane.local(center);
    let [x, y] = std::array::from_fn(|i| point[i] - slot.center[i]);
    let [u, v] = slot.axis;
    let along = x * u + y * v;
    if along < -slot.half {
        Start
    } else if along > slot.half {
        End
    } else if y * u - x * v > 0. {
        Left
    } else {
        Right
    }
}

fn newly_formed(
    triangle: Triangle,
    before: &SurfaceProbe,
    after: &SurfaceProbe,
    tolerance: f64,
) -> bool {
    let [a, b, c] = triangle.points;
    let changed = |p: Point| {
        let tolerance = tolerance
            .max(4. * f64::from(f32::EPSILON) * p.into_iter().map(f64::abs).fold(1., f64::max));
        !before.has_surface(p, triangle.normal, tolerance)
            && after.has_surface(p, triangle.normal, tolerance)
    };
    // A centroid is a cheap rejection; require interior witnesses across the
    // triangle before assigning ownership to a treatment.
    changed(std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.))
        && (0..3).all(|corner| {
            changed(std::array::from_fn(|j| {
                0.2 * (a[j] + b[j] + c[j]) + 0.4 * triangle.points[corner][j]
            }))
        })
}

pub struct SurfaceProbe {
    triangles: Vec<Triangle>,
    index: Vec<usize>,
    nodes: Vec<Node>,
}

impl SurfaceProbe {
    pub fn new(mesh: &Mesh) -> Self {
        let triangles: Vec<_> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|ids| Triangle::new(ids.map(|i| mesh.positions[i as usize].map(f64::from))))
            .collect();
        let mut index: Vec<_> = (0..triangles.len()).collect();
        let mut nodes = Vec::new();
        if !index.is_empty() {
            build_index(&triangles, &mut index, 0, &mut nodes);
        }
        Self {
            triangles,
            index,
            nodes,
        }
    }

    fn has_surface(&self, p: Point, n: Point, tolerance: f64) -> bool {
        let offset = 4. * tolerance;
        let ray = Ray {
            origin: std::array::from_fn(|i| p[i] + n[i] * offset),
            direction: n.map(|v| -v),
            minimum: 0.,
        };
        let end: Point = std::array::from_fn(|i| p[i] - n[i] * tolerance);
        // Enclose the short probe and pad its bounds for roundoff at the ends.
        let bounds = Bounds {
            lo: std::array::from_fn(|i| ray.origin[i].min(end[i]) - tolerance),
            hi: std::array::from_fn(|i| ray.origin[i].max(end[i]) + tolerance),
        };
        nearest_triangle(
            &self.triangles,
            &self.index,
            &self.nodes,
            ray,
            offset + tolerance,
            Some(bounds),
        )
        .is_some_and(|(i, depth)| {
            (offset - depth).abs() <= tolerance && dot(self.triangles[i].normal, n) > 0.9999
        })
    }
}

fn nearest_triangle(
    triangles: &[Triangle],
    index: &[usize],
    nodes: &[Node],
    ray: Ray,
    nearest: f64,
    probe: Option<Bounds>,
) -> Option<(usize, f64)> {
    if nodes.is_empty() {
        return None;
    }
    let mut best = nearest;
    let mut triangle = None;
    // Balanced median splitting bounds the stack even for dense imported geometry.
    let mut pending = [0; usize::BITS as usize];
    let mut count = 1;
    while count != 0 {
        count -= 1;
        let node = &nodes[pending[count]];
        if !probe.map_or_else(|| node.bounds.hits(ray, best), |b| b.overlaps(node.bounds)) {
            continue;
        }
        if let Some([a, b]) = node.split {
            pending[count] = a;
            pending[count + 1] = b;
            count += 2;
            continue;
        }
        for &i in &index[node.range.clone()] {
            let face = &triangles[i];
            if probe.is_none_or(|b| b.overlaps(face.bounds))
                && let Some(depth) = face.depth(ray)
                && depth >= ray.minimum
                && depth < best
            {
                best = depth;
                triangle = Some(i);
            }
        }
    }
    Some((triangle?, best))
}

fn build_index(
    triangles: &[Triangle],
    index: &mut [usize],
    start: usize,
    nodes: &mut Vec<Node>,
) -> usize {
    let bounds = index
        .iter()
        .map(|&i| triangles[i].bounds)
        .reduce(Bounds::include)
        .unwrap();
    let slot = nodes.len();
    nodes.push(Node {
        bounds,
        range: start..start + index.len(),
        split: None,
    });
    if index.len() > 8 {
        let axis = (0..3)
            .max_by(|&a, &b| {
                (bounds.hi[a] - bounds.lo[a]).total_cmp(&(bounds.hi[b] - bounds.lo[b]))
            })
            .unwrap();
        let mid = index.len() / 2;
        let center = |i: usize| {
            let b = triangles[i].bounds;
            b.lo[axis] + b.hi[axis]
        };
        index.select_nth_unstable_by(mid, |&a, &b| {
            center(a).total_cmp(&center(b)).then(a.cmp(&b))
        });
        let (a, b) = index.split_at_mut(mid);
        let a = build_index(triangles, a, start, nodes);
        let b = build_index(triangles, b, start + mid, nodes);
        nodes[slot].split = Some([a, b]);
    }
    slot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filleted_slot_rims_keep_the_pegboard_top_flat() {
        let source = include_str!("../../../examples/pegboard-movie.scadence").replace(
            "chamfer(body_4, { distance: 0.6, rims:",
            "fillet(body_4, { radius: 0.6, rims:",
        );
        let rendered = scadence_openscad::render_model(&source, None)
            .result
            .unwrap();
        assert!(rendered.step_issues.is_empty());
        let mesh = &rendered
            .bodies
            .iter()
            .find(|(id, _)| id == "body_1")
            .unwrap()
            .1;
        let body = Geometry::new(mesh, false, true);
        let normals = body.smooth_normals.as_ref().unwrap();
        let mut top = 0;
        for (tri, normals) in body.triangles.iter().zip(normals) {
            if tri.points.iter().all(|p| p[2] == 4.) {
                assert_eq!(*normals, [[0., 0., 1.]; 3]);
                top += 1;
            }
        }
        assert!(top > 100, "expected the perforated top");
        assert!(normals.iter().any(|corners| corners[0] != corners[1]));
    }

    #[test]
    fn short_surface_probes_keep_nearby_faces_and_reject_misses() {
        let mesh = scadence_openscad::render_buffer("translate([100,0,0]) cube([10,8,6]);", None)
            .unwrap()
            .mesh;
        let probe = SurfaceProbe::new(&mesh);
        let tolerance = 0.0001;
        for (point, normal, hit) in [
            ([105., 4., 6. + tolerance / 2.], [0., 0., 1.], true),
            ([105., 4., -tolerance / 2.], [0., 0., -1.], true),
            ([99., 4., 6.], [0., 0., 1.], false),
            ([105., 4., 6. + 2. * tolerance], [0., 0., 1.], false),
            ([105., 4., 6.], [0., 0., -1.], false),
        ] {
            assert_eq!(probe.has_surface(point, normal, tolerance), hit);
        }
    }

    #[test]
    fn treatment_witnesses_require_a_unique_owner() {
        use scadence_openscad::model::SlotSide;
        let end = Witness::Step(1, Some((0, SlotSide::End)));
        let wall = Witness::Step(1, Some((0, SlotSide::Left)));
        assert!(matches!(end.join(wall), Witness::Step(1, None)));
        assert!(matches!(
            end.join(Witness::Step(2, None)),
            Witness::Ambiguous
        ));
        assert!(matches!(end.join(Witness::Ordinary), Witness::Ambiguous));
    }

    #[test]
    fn box_groups_face_triangles_without_diagonals() {
        let mesh = scadence_openscad::render_buffer("cube([10,8,6]);", None)
            .unwrap()
            .mesh;
        let body = Geometry::new(&mesh, false, false);
        assert_eq!(body.patches.len(), 6);
        assert_eq!(body.feature_edges.len(), 12);
        assert!(
            body.patches
                .iter()
                .all(|p| p.selectable && p.vertices.len() == 6 && p.edges.len() == 4)
        );
        let a = body
            .hit(
                Ray {
                    origin: [2., 2., -3.],
                    direction: [0., 0., 1.],
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap();
        let b = body
            .hit(
                Ray {
                    origin: [8., 6., -3.],
                    direction: [0., 0., 1.],
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap();
        assert_eq!(a.patch, b.patch);
        assert_eq!(a.depth, 3.);
        let bottom = body.named_box_face(a.patch.unwrap()).unwrap();
        assert_eq!(bottom.face, BoxFace::Bottom);
        assert_eq!(bottom.center, [5., 4., 0.]);
        let right = body
            .hit(
                Ray {
                    origin: [14., 2., 4.],
                    direction: [-1., 0., 0.],
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap();
        assert_eq!(
            body.named_box_face(right.patch.unwrap()).unwrap().face,
            BoxFace::Right
        );
        assert!(
            body.hit(
                Ray {
                    origin: [2., 2., -3.],
                    direction: [0., 0., 1.],
                    minimum: 0.,
                },
                2.
            )
            .is_none()
        );
    }

    #[test]
    fn chamfer_keeps_a_selectable_flat_bevel_and_sharp_borders() {
        let source = "// scadence-model:1\nconst box1 = box({ size: [10, 10, 10] });\nconst cut = chamfer(box1, { edges: [box1.edge(\"top\", \"front\")], distance: 2 });";
        let result = scadence_openscad::render_model(source, None)
            .result
            .unwrap();
        let body = Geometry::new(&result.bodies[0].1, false, false);
        let pick = |origin, direction| {
            body.hit(
                Ray {
                    origin,
                    direction,
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap()
            .patch
            .unwrap()
        };
        let top = pick([5., 5., 12.], [0., 0., -1.]);
        let bevel = pick([5., 1., 12.], [0., 0., -1.]);
        assert_ne!(top, bevel);
        assert!(body.smooth_normals.is_none());
        assert_eq!(body.feature_edges.len(), 15);
    }

    #[test]
    fn curved_slot_wall_is_one_face_and_does_not_absorb_the_tangent_flat() {
        let mesh = scadence_openscad::render_buffer(
            "difference() { cube([40,20,10]); hull() for(x=[12,28]) translate([x,10,-1]) cylinder(r=4,h=12,$fn=32); }",
            None,
        ).unwrap().mesh;
        let body = Geometry::new(&mesh, false, false);
        let pick = |origin, direction| {
            // Rays start inside the hole here, so ignore surfaces behind the origin.
            let (i, _) = body
                .triangles
                .iter()
                .enumerate()
                .filter_map(|(i, tri)| {
                    tri.depth(Ray {
                        origin,
                        direction,
                        minimum: 0.,
                    })
                    .filter(|&t| t > 0.)
                    .map(|t| (i, t))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            body.triangle_patch[i]
                .filter(|&p| body.patches[p].selectable)
                .unwrap()
        };
        let arc = pick([28., 10., 4.], [1., 0.3, 0.]);
        assert_eq!(arc, pick([28., 10., 6.], [1., -0.5, 0.]));
        assert_ne!(arc, pick([20., 10., 4.], [0., 1., 0.]));
        assert_ne!(arc, pick([12., 10., 4.], [-1., 0., 0.]));
        assert!(body.patches[arc].vertices.len() > 6);
    }

    #[test]
    fn filleted_box_keeps_flat_faces_and_selects_the_whole_rounded_band() {
        let mesh = &scadence_openscad::render_model(
            include_str!("../../../examples/fillet-box.scadence"),
            None,
        )
        .result
        .unwrap()
        .bodies[0]
            .1;
        let body = Geometry::new(mesh, true, false);
        let pick = |origin, direction| {
            body.hit(
                Ray {
                    origin,
                    direction,
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap()
            .patch
            .unwrap()
        };
        let top = pick([15., 10., 15.], [0., 0., -1.]);
        let front = pick([15., -5., 5.], [0., 1., 0.]);
        let arc = pick([15., -3., 12.], [0., 1., -0.8]);
        assert_eq!(arc, pick([18., -1., 13.], [0., 0.75, -1.]));
        assert_ne!(top, front);
        assert_ne!(arc, front);
        assert_ne!(arc, top);
        assert!(body.patches[arc].vertices.len() > 6);
        let corner = pick([35., -5., 15.], [-1., 1., -1.]);
        assert_eq!(corner, pick([35., -5., 15.5], [-1., 1., -1.]));
        assert_ne!(corner, arc);
        assert_eq!(
            body.patches.iter().filter(|patch| patch.selectable).count(),
            26
        );
    }

    #[test]
    fn disconnected_coplanar_faces_do_not_merge() {
        let mesh =
            scadence_openscad::render_buffer("union(){cube(4);translate([10,0,0]) cube(4);}", None)
                .unwrap()
                .mesh;
        let body = Geometry::new(&mesh, false, false);
        let hit = |x| {
            body.hit(
                Ray {
                    origin: [x, 2., -3.],
                    direction: [0., 0., 1.],
                    minimum: 0.,
                },
                f64::INFINITY,
            )
            .unwrap()
            .patch
        };
        assert_ne!(hit(2.), hit(12.));
        assert!(body.named_box_face(hit(2.).unwrap()).is_none());
        assert_eq!(body.feature_edges.len(), 24);
    }
}
