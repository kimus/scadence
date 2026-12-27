use std::collections::BTreeMap;

use scadence_viewport::Mesh;

use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SeamRef {
    BoxSide(BoxFace),
    Sketch {
        cap: BoxFace,
        wall: WallRef,
    },
    SketchCorner {
        walls: [WallRef; 2],
    },
    BooleanWall {
        cap: BoxFace,
        cut: String,
        face: BoxFace,
    },
}

impl SeamRef {
    pub fn source(&self) -> String {
        match self {
            Self::BoxSide(side) => format!("[\"top\", {:?}]", side.name()),
            Self::Sketch { cap, wall } => format!("[{:?}, {wall:?}]", cap.name()),
            Self::SketchCorner { walls: [a, b] } => format!("[\"corner\", {a:?}, {b:?}]"),
            Self::BooleanWall { cap, cut, face } => format!(
                "[{:?}, {{ cut: {cut}, face: {:?} }}]",
                cap.name(),
                face.name()
            ),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::BoxSide(side) => format!("Top · {}", side.name()),
            Self::Sketch { cap, wall } => format!("{} · {}", cap.name(), wall[0]),
            Self::SketchCorner { walls: [a, b] } => format!("Corner · {} / {}", a[0], b[0]),
            Self::BooleanWall { cap, cut, face } => {
                format!("{} · {cut} / {}", cap.name(), face.name())
            }
        }
    }
}

type Point = [f64; 3];

#[derive(Clone, Debug)]
pub struct StraightSeam {
    pub reference: SeamRef,
    pub ends: [Point; 2],
    // A clipped outside corner still cuts through the bevel junction, not
    // just to the end of its selected seam where that would leave a ledge.
    pub(crate) cut_ends: Option<[Point; 2]>,
    pub inward: [Point; 2],
    pub limit: f64,
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Point, b: Point) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}

fn blank_ancestor<'a>(model: &'a Model, mut feature: &'a Feature) -> Option<&'a Feature> {
    loop {
        feature = match &feature.geometry {
            Geometry::Boolean {
                op: SolidOperation::Subtract,
                target,
                removed: false,
                ..
            }
            | Geometry::SeamTreatment { target, .. }
            | Geometry::RimTreatment { target, .. } => model.by_binding(target)?,
            _ => return Some(feature),
        };
    }
}

pub(crate) fn sketch_ancestor<'a>(model: &'a Model, feature: &'a Feature) -> Option<&'a Feature> {
    blank_ancestor(model, feature).filter(|base| {
        matches!(
            base.geometry,
            Geometry::Extrude { .. }
                | Geometry::WallMove { .. }
                | Geometry::SolidExtrude {
                    sketch_backed: true,
                    ..
                }
        )
    })
}

pub(crate) fn box_slab(
    model: &Model,
    source: &str,
    feature: &Feature,
    evaluate: &mut impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Option<(usize, f64, f64)> {
    let base = blank_ancestor(model, feature)?;
    let binding = if base.has_box_faces() {
        base.binding.as_str()
    } else {
        top_rim_blank(model, base)?.1
    };
    let b = box_face::extents(model, source, binding)?;
    let v = evaluate(&[&b.at[2], &b.size[2]])?;
    (v[1] > 0.).then_some((2, v[0], v[0] + v[1]))
}

pub(crate) fn rectangular_hole_candidates(
    model: &Model,
    source: &str,
    feature: &Feature,
    prism: Option<&wall::Prism>,
    mut evaluate: impl FnMut(&[&str]) -> Option<Vec<f64>>,
) -> Vec<StraightSeam> {
    let cutters: Vec<_> = rim::slots::available_cuts(model, feature)
        .into_iter()
        .filter_map(|(cut, cutter)| {
            let cutter = model
                .by_binding(cutter)?
                .has_box_faces()
                .then(|| box_face::extents(model, source, cutter))??;
            Some((cut, cutter))
        })
        .collect();
    if cutters.is_empty() {
        return vec![];
    }
    let slab = prism
        .map(wall::Prism::cap_positions)
        .or_else(|| box_slab(model, source, feature, &mut evaluate));
    let Some((normal, bottom, top)) = slab else {
        return vec![];
    };
    let mut candidates = Vec::new();
    for (cut, cutter) in cutters {
        let fields: Vec<_> = cutter
            .at
            .iter()
            .chain(&cutter.size)
            .map(String::as_str)
            .collect();
        let Some(v) = evaluate(&fields) else {
            continue;
        };
        let [x, y, z, w, d, h] = v[..] else {
            continue;
        };
        let base = [x, y, z];
        let size = [w, d, h];
        let tolerance = 8. * f64::from(f32::EPSILON) * bottom.abs().max(top.abs()).max(1.);
        if !v.iter().all(|v| v.is_finite())
            || size.iter().any(|d| *d <= 0.)
            || base[normal] > bottom.min(top) + tolerance
            || base[normal] + size[normal] < bottom.max(top) - tolerance
        {
            continue;
        }
        for (cap, plane, inside) in [
            (BoxFace::Top, top, (bottom - top).signum()),
            (BoxFace::Bottom, bottom, (top - bottom).signum()),
        ] {
            for face in BoxFace::ALL {
                let (wall, sign) = face.orientation();
                if wall == normal {
                    continue;
                }
                let along = 3 - wall - normal;
                let ends = [base[along], base[along] + size[along]].map(|t| {
                    let mut p = base;
                    p[normal] = plane;
                    p[along] = t;
                    if sign > 0 {
                        p[wall] += size[wall];
                    }
                    p
                });
                let mut cap_inside = [0.; 3];
                cap_inside[normal] = inside;
                candidates.push(StraightSeam {
                    reference: SeamRef::BooleanWall {
                        cap,
                        cut: cut.binding.clone(),
                        face,
                    },
                    ends,
                    inward: [face.normal().map(f64::from), cap_inside],
                    cut_ends: None,
                    limit: (top - bottom).abs().min(size[wall].min(size[along]) * 0.5),
                });
            }
        }
    }
    candidates
}

pub(crate) fn frame(model: &Model, source: &str, feature: &Feature) -> Option<[String; 7]> {
    let (blank, box_binding) = top_rim_blank(model, feature)?;
    let b = box_face::extents(model, source, box_binding)?;
    let Geometry::EdgeTreatment { amount, .. } = &blank.geometry else {
        return None;
    };
    let [x, y, z] = b.at;
    let [w, depth, h] = b.size;
    Some([x, y, z, w, depth, h, source[amount.clone()].into()])
}

pub(crate) fn box_candidates([x, y, z, w, depth, h, radius]: [f64; 7]) -> Vec<StraightSeam> {
    if !(h > 0. && radius > 0. && 2. * radius < w.min(depth)) {
        return vec![];
    }
    let base = [x, y, z];
    let size = [w, depth, h];
    [BoxFace::Left, BoxFace::Right, BoxFace::Front, BoxFace::Back]
        .into_iter()
        .map(|side| {
            let (axis, sign) = side.orientation();
            let along = 1 - axis;
            let ends = [base[along] + radius, base[along] + size[along] - radius].map(|v| {
                let mut p = [0., 0., z + h];
                p[axis] = base[axis] + if sign > 0 { size[axis] } else { 0. };
                p[along] = v;
                p
            });
            StraightSeam {
                reference: SeamRef::BoxSide(side),
                ends,
                inward: [side.normal().map(|n| -f64::from(n)), [0., 0., -1.]],
                cut_ends: None,
                limit: h.min(radius),
            }
        })
        .collect()
}

impl StraightSeam {
    /// Match the interval shared by the two source-backed faces. A cut
    /// that leaves multiple fragments must not redirect the edit to one.
    pub(crate) fn resolve_on_mesh(&mut self, mesh: &Mesh) -> bool {
        let [a, b] = self.ends;
        let along = sub(b, a);
        let length = dot(along, along).sqrt();
        let axis = along.map(|v| v / length);
        let tolerance = 8.
            * f64::from(f32::EPSILON)
            * self
                .ends
                .into_iter()
                .flatten()
                .map(f64::abs)
                .fold(1., f64::max);
        if length <= tolerance {
            return false;
        }
        let planes = |p: Point| self.inward.map(|n| dot(n, sub(p, a)).abs() <= tolerance);
        let mut edges = BTreeMap::<[[u32; 3]; 2], ([f64; 2], u8)>::new();
        for ids in mesh.indices.as_chunks::<3>().0 {
            let vertices = ids.map(|i| mesh.positions[i as usize]);
            let points = vertices.map(|p| p.map(f64::from));
            let hit = points.map(planes);
            let normal = cross(sub(points[1], points[0]), sub(points[2], points[0]));
            let flag = if hit.iter().all(|p| p[0]) && dot(normal, self.inward[0]) < 0. {
                1
            } else if hit.iter().all(|p| p[1]) && dot(normal, self.inward[1]) < 0. {
                2
            } else {
                continue;
            };
            for i in 0..3 {
                let j = (i + 1) % 3;
                if !hit[i].into_iter().all(|v| v) || !hit[j].into_iter().all(|v| v) {
                    continue;
                }
                let t = [i, j].map(|k| dot(sub(points[k], a), axis));
                if (t[0] - t[1]).abs() <= tolerance {
                    continue;
                }
                let mut key =
                    [i, j].map(|k| vertices[k].map(|v| if v == 0. { 0 } else { v.to_bits() }));
                key.sort_unstable();
                edges
                    .entry(key)
                    .or_insert(([t[0].min(t[1]), t[0].max(t[1])], 0))
                    .1 |= flag;
            }
        }
        let mut shared: Vec<_> = edges
            .into_values()
            .filter_map(|(range, faces)| (faces == 3).then_some(range))
            .collect();
        shared.sort_by(|x, y| x[0].total_cmp(&y[0]));
        let (Some(first), Some(last)) = (shared.first(), shared.last()) else {
            return false;
        };
        if !shared
            .windows(2)
            .all(|p| (p[0][1] - p[1][0]).abs() <= tolerance)
        {
            return false;
        }
        if self.cut_ends.is_none() {
            return first[0].abs() <= tolerance && (last[1] - length).abs() <= tolerance;
        }
        // A top/bottom treatment can trim a vertical corner. Require a single
        // surviving run on the original pair of walls, not an arbitrary fragment.
        if first[0] < -tolerance || last[1] > length + tolerance || last[1] - first[0] <= tolerance
        {
            return false;
        }
        self.ends = [first[0], last[1]]
            .map(|t| std::array::from_fn(|i| a[i] + t.clamp(0., length) * axis[i]));
        true
    }
}

pub(super) fn emit(
    target: &str,
    seams: &[StraightSeam],
    distance: f64,
    kind: EdgeTreatment,
) -> String {
    let cutters = seams
        .iter()
        .map(|seam| cutter(seam, distance, kind))
        .collect::<Vec<_>>()
        .join(" ");
    format!("difference() {{ scadence_body_{target}(); union() {{ {cutters} }} }}")
}

fn cutter(seam: &StraightSeam, distance: f64, kind: EdgeTreatment) -> String {
    let [across, down] = seam.inward;
    let e = distance * 0.001;
    // Overrun the supporting planes but cap the cutter at the selected endpoints.
    let mut profile = vec![[-e, -e]];
    match kind {
        EdgeTreatment::Chamfer => profile.extend([[distance + e, -e], [-e, distance + e]]),
        EdgeTreatment::Fillet => {
            profile.push([distance, -e]);
            let n = fillet::SEGMENTS;
            profile.extend((0..=n).map(|i| {
                let [x, y, _] = fillet::unit([i, n - i, 0]);
                [distance * (1. - x), distance * (1. - y)]
            }));
            profile.push([-e, distance]);
        }
    }
    let ends = seam.cut_ends.unwrap_or(seam.ends);
    let points: Vec<_> = ends
        .into_iter()
        .flat_map(|end| {
            profile.iter().map(move |&[u, v]| {
                std::array::from_fn::<_, 3, _>(|i| end[i] + across[i] * u + down[i] * v)
            })
        })
        .collect();
    // The rounded cross-section is concave, but both end caps can be triangulated
    // as a fan from the overrun corner.
    let n = profile.len();
    let mut faces = Vec::new();
    for i in 1..n - 1 {
        faces.extend([vec![0, i, i + 1], vec![n, n + i + 1, n + i]]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push(vec![i, i + n, j + n, j]);
    }
    if dot(cross(across, down), sub(ends[1], ends[0])) < 0. {
        for face in &mut faces {
            face.reverse();
        }
    }
    format!("polyhedron(points={points:?}, faces={faces:?});")
}
