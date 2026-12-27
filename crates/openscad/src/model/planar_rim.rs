//! Contour-based treatments of a complete rim on a named exterior plane.
use super::{BoxFace, EdgeTreatment, SketchPlane, face, finished_cap, rim};
use scadence_viewport::Mesh;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlanarRim {
    pub face: BoxFace,
    pub inner: bool,
}

impl PlanarRim {
    pub fn source(self) -> String {
        let kind = if self.inner { "inner" } else { "outer" };
        format!("{{ face: {:?}, loop: {kind:?} }}", self.face.name())
    }

    pub fn label(self) -> String {
        let kind = if self.inner { "inner" } else { "outer" };
        format!("{} · {kind} rim", self.face.name())
    }

    /// The selection must match one full boundary, not a triangle or an edge ordinal.
    pub fn matches(self, mesh: &Mesh, segments: &[[[f64; 3]; 2]]) -> bool {
        let Some(section) = section(mesh, self) else {
            return false;
        };
        let (axis, _) = self.face.orientation();
        let Section {
            plane,
            paths,
            rim,
            tolerance,
            ..
        } = section;
        if segments
            .iter()
            .flatten()
            .any(|p| (p[axis] - plane.origin[axis]).abs() > tolerance)
        {
            return false;
        }
        let segments: Vec<_> = segments
            .iter()
            .map(|edge| edge.map(|p| plane.local(p)))
            .collect();
        let path = &paths[rim];
        covers(path, &segments, tolerance)
            && segments.iter().all(|&[a, b]| {
                [a, midpoint(a, b), b]
                    .into_iter()
                    .all(|p| on_path(path, p, tolerance))
            })
    }
}

struct Section {
    plane: SketchPlane,
    paths: Vec<Vec<face::Point>>,
    rim: usize,
    thickness: f64,
    tolerance: f64,
}

fn section(mesh: &Mesh, reference: PlanarRim) -> Option<Section> {
    let (axis, sign) = reference.face.orientation();
    let [lo, hi] = mesh
        .positions
        .iter()
        .map(|p| f64::from(p[axis]))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| {
            [lo.min(p), hi.max(p)]
        });
    let coordinate = if sign < 0 { lo } else { hi };
    if !coordinate.is_finite() || hi <= lo {
        return None;
    }
    let mut origin = [0.; 3];
    origin[axis] = coordinate;
    let plane = SketchPlane::from_face(reference.face, origin);
    let (segments, tolerance) = rim::slots::plane_segments(mesh, axis, coordinate);
    let mut paths = finished_cap::loops(
        segments
            .into_iter()
            .map(|segment| segment.map(|p| plane.local(p))),
    )?;
    if !face::one_connected_profile(&paths) || (reference.inner && paths.len() != 2) {
        return None;
    }
    // In a connected profile the enclosing loop has the largest absolute area.
    let outside = (0..paths.len())
        .max_by(|&a, &b| area(&paths[a]).abs().total_cmp(&area(&paths[b]).abs()))?;
    paths.swap(0, outside);
    let index = usize::from(reference.inner);
    // Convex offsets preserve the correspondence of vertices and do not guess at a topology change.
    convex(&mut paths[0], tolerance)?;
    if reference.inner {
        convex(&mut paths[index], tolerance)?;
    }
    Some(Section {
        plane,
        paths,
        rim: index,
        thickness: hi - lo,
        tolerance,
    })
}

fn sub(a: face::Point, b: face::Point) -> face::Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: face::Point, b: face::Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot(a: face::Point, b: face::Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: face::Point) -> f64 {
    a[0].hypot(a[1])
}
fn edges(path: &[face::Point]) -> impl Iterator<Item = (face::Point, face::Point)> + '_ {
    path.iter()
        .copied()
        .zip(path.iter().copied().cycle().skip(1))
}
fn area(path: &[face::Point]) -> f64 {
    edges(path).map(|(a, b)| cross(a, b)).sum()
}

fn on_segment(a: face::Point, b: face::Point, p: face::Point, tolerance: f64) -> bool {
    let edge = sub(b, a);
    let span = len(edge);
    span > 0.
        && cross(edge, sub(p, a)).abs() <= span * tolerance
        && dot(sub(p, a), edge) >= -span * tolerance
        && dot(sub(p, b), edge) <= span * tolerance
}

fn on_path(path: &[face::Point], p: face::Point, tolerance: f64) -> bool {
    edges(path).any(|(a, b)| on_segment(a, b, p, tolerance))
}

fn midpoint(a: face::Point, b: face::Point) -> face::Point {
    std::array::from_fn(|i| (a[i] + b[i]) * 0.5)
}

fn covers(path: &[face::Point], segments: &[[face::Point; 2]], tolerance: f64) -> bool {
    edges(path).all(|(a, b)| {
        [a, midpoint(a, b)].into_iter().all(|p| {
            segments
                .iter()
                .any(|&[a, b]| on_segment(a, b, p, tolerance))
        })
    })
}

// Reject a tapered or already eased wall rather than applying a square-edge profile to it.
fn upright_wall(
    mesh: &Mesh,
    plane: SketchPlane,
    path: &[face::Point],
    amount: f64,
    tolerance: f64,
) -> bool {
    let normal = plane.normal();
    for depth in [0.25 * amount, 0.75 * amount] {
        let segments: Vec<_> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|ids| {
                let points = ids.map(|id| mesh.positions[id as usize].map(f64::from));
                let heights = points.map(|p| {
                    (0..3)
                        .map(|i| (p[i] - plane.origin[i]) * normal[i])
                        .sum::<f64>()
                        + depth
                });
                let mut section = [None; 3];
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    let [a, b] = [heights[i], heights[j]];
                    if (a < 0.) != (b < 0.) {
                        let t = a / (a - b);
                        section[i] = Some(plane.local(std::array::from_fn(|k| {
                            points[i][k] + t * (points[j][k] - points[i][k])
                        })));
                    }
                }
                let mut points = section.into_iter().flatten();
                Some([points.next()?, points.next()?])
            })
            .collect();
        if !covers(path, &segments, tolerance * 2.) {
            return false;
        }
    }
    true
}

fn convex(path: &mut Vec<face::Point>, tolerance: f64) -> Option<()> {
    if area(path) < 0. {
        path.reverse();
    }
    let n = path.len();
    let mut keep = Vec::new();
    for i in 0..n {
        let a = sub(path[i], path[(i + n - 1) % n]);
        let b = sub(path[(i + 1) % n], path[i]);
        let c = cross(a, b);
        let eps = len(a).max(len(b)) * tolerance;
        if c < -eps || (c <= eps && dot(a, b) <= 0.) {
            return None;
        }
        if c > eps {
            keep.push(path[i]);
        }
    }
    if !(3..=512).contains(&keep.len()) {
        return None;
    }
    *path = keep;
    Some(())
}

fn offset(path: &[face::Point], inset: f64, tolerance: f64) -> Option<Vec<face::Point>> {
    let inward = |a, b| {
        let e = sub(b, a);
        let d = len(e);
        [-e[1] / d, e[0] / d]
    };
    let n = path.len();
    let moved: Vec<_> = (0..n)
        .map(|i| {
            let p = path[i];
            let u = inward(path[(i + n - 1) % n], p);
            let v = inward(p, path[(i + 1) % n]);
            let scale = inset / (1. + dot(u, v));
            std::array::from_fn(|j| p[j] + scale * (u[j] + v[j]))
        })
        .collect();
    let valid = edges(&moved)
        .zip(edges(path))
        .all(|((a, b), (c, d))| dot(sub(b, a), sub(d, c)) > len(sub(d, c)) * tolerance);
    valid.then_some(moved)
}

fn encloses(outer: &[face::Point], inner: &[face::Point], tolerance: f64) -> bool {
    edges(outer).all(|(a, b)| {
        let e = sub(b, a);
        inner
            .iter()
            .all(|&p| cross(e, sub(p, a)) > len(e) * tolerance)
    })
}

pub(crate) fn emit(
    target: &str,
    mesh: &Mesh,
    reference: PlanarRim,
    amount: f64,
    kind: EdgeTreatment,
) -> Result<String, String> {
    let section = section(mesh, reference)
        .ok_or("Selected planar rim no longer matches one supported convex loop")?;
    let Section {
        plane,
        paths,
        rim,
        thickness,
        tolerance,
    } = section;
    if !amount.is_finite() || amount <= tolerance || amount >= thickness - tolerance {
        return Err("The rim amount must be positive and leave some thickness".into());
    }
    let path = &paths[rim];
    if !upright_wall(mesh, plane, path, amount, tolerance) {
        return Err("The rim needs a straight perpendicular wall through the full setback".into());
    }
    let sign = if reference.inner { -1. } else { 1. };
    let inset =
        |d| offset(path, sign * d, tolerance).ok_or("The rim offset collapses or reverses an edge");
    let finish = inset(amount)?;
    if (reference.inner && !encloses(&paths[0], &finish, tolerance))
        || (!reference.inner
            && paths[1..]
                .iter()
                .any(|hole| !encloses(&finish, hole, tolerance)))
    {
        return Err("The rim offset crosses another boundary of the face".into());
    }
    let steps = if kind == EdgeTreatment::Chamfer {
        1
    } else {
        12
    };
    let mut rings = Vec::with_capacity(steps + 2);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let (height, inset_fraction) = if steps == 1 {
            (t, t)
        } else {
            let (sin, cos) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
            (sin, 1. - cos)
        };
        rings.push((inset(amount * inset_fraction)?, amount * (height - 1.)));
    }
    rings.push((finish, tolerance * 2.));
    let loft = loft(plane, &rings);
    if reference.inner {
        return Ok(format!(
            "difference() {{ scadence_body_{target}(); {loft} }}"
        ));
    }
    // Only remove the narrow band between the original perimeter and the new surface.
    let outside =
        offset(path, -2. * tolerance, tolerance).ok_or("Outer rim could not be extended")?;
    let stock = self::loft(
        plane,
        &[(outside.clone(), -amount), (outside, tolerance * 2.)],
    );
    Ok(format!(
        "difference() {{ scadence_body_{target}(); difference() {{ {stock} {loft} }} }}"
    ))
}

fn loft(plane: SketchPlane, rings: &[(Vec<face::Point>, f64)]) -> String {
    let n = rings[0].0.len();
    let normal = plane.normal();
    let points: Vec<_> = rings
        .iter()
        .flat_map(|(path, z)| {
            path.iter().map(move |p| {
                let on_plane = plane.world(*p);
                std::array::from_fn::<_, 3, _>(|i| on_plane[i] + z * normal[i])
            })
        })
        .collect();
    let faces = rim::ring_faces(n, rings.len());
    format!("polyhedron(points={points:?}, faces={faces:?});")
}
