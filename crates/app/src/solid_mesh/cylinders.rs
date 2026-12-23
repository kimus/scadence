use super::*;

struct Join {
    faces: [usize; 2],
    axis: usize,
    center: [f64; 2],
    radius: f64,
}

/// Recover cylindrical surfaces from runs of chords on a common circle, rather
/// than merging every shallow seam (which would pull tangent flats into the round).
pub(super) fn groups(
    triangles: &[Triangle],
    planar: &[usize],
    adjacency: &BTreeMap<[usize; 2], Vec<usize>>,
    points: &[[f32; 3]],
    tolerance: f64,
    parents: &mut [usize],
) -> Vec<bool> {
    let mut bounds = vec![None; triangles.len()];
    for (i, triangle) in triangles.iter().enumerate() {
        let slot: &mut Option<Bounds> = &mut bounds[planar[i]];
        *slot = Some(slot.map_or(triangle.bounds, |b| b.include(triangle.bounds)));
    }
    let mut joins = Vec::new();
    let mut neighbors = BTreeMap::<usize, Vec<usize>>::new();
    for (&segment, faces) in adjacency {
        let &[a, b] = faces.as_slice() else { continue };
        let [a, b] = [planar[a], planar[b]];
        if a == b || dot(triangles[a].normal, triangles[b].normal) < SMOOTH_COS {
            continue;
        }
        let [p, q] = segment.map(|index| points[index].map(f64::from));
        let delta = sub(p, q).map(f64::abs);
        let Some(axis) = (0..3)
            .find(|&i| delta[i] > tolerance && (0..3).all(|j| i == j || delta[j] <= tolerance))
        else {
            continue;
        };
        let [x, y] = [(axis + 1) % 3, (axis + 2) % 3];
        let other_end = |i: usize| {
            let normal = triangles[i].normal;
            if normal[axis].abs() > 1e-5 {
                return None;
            }
            let direction = [-normal[y], normal[x]];
            let b = bounds[i]?;
            let j = usize::from(direction[1].abs() > direction[0].abs());
            let k = [x, y][j];
            let low = b.lo[k] - p[k];
            let high = b.hi[k] - p[k];
            if low.abs().min(high.abs()) > tolerance * 4. {
                return None;
            }
            let extent = if low.abs() > high.abs() { low } else { high };
            Some(direction.map(|d| d * extent / direction[j]))
        };
        let (Some(u), Some(v)) = (other_end(a), other_end(b)) else {
            continue;
        };
        let det = u[0] * v[1] - u[1] * v[0];
        let uu = u[0] * u[0] + u[1] * u[1];
        let vv = v[0] * v[0] + v[1] * v[1];
        if det.abs() <= 0.01 * (uu * vv).sqrt() || uu.max(vv) > 6.25 * uu.min(vv) {
            continue;
        }
        let offset = [
            (uu * v[1] - vv * u[1]) / (2. * det),
            (u[0] * vv - v[0] * uu) / (2. * det),
        ];
        let center = [p[x] + offset[0], p[y] + offset[1]];
        let radius = offset[0].hypot(offset[1]);
        for face in [a, b] {
            neighbors.entry(face).or_default().push(joins.len());
        }
        joins.push(Join {
            faces: [a, b],
            axis,
            center,
            radius,
        });
    }
    let mut curved = vec![false; parents.len()];
    for (i, join) in joins.iter().enumerate() {
        let eps = (join.radius * 0.002).max(tolerance * 24.);
        if join
            .faces
            .iter()
            .flat_map(|face| &neighbors[face])
            .any(|&j| {
                let other = &joins[j];
                i != j
                    && join.axis == other.axis
                    && (join.radius - other.radius).abs() <= eps
                    && (join.center[0] - other.center[0]).hypot(join.center[1] - other.center[1])
                        <= eps
            })
        {
            let [a, b] = join.faces.map(|face| root(parents, face));
            if a != b {
                parents[a.max(b)] = a.min(b);
            }
            for face in join.faces {
                curved[face] = true;
            }
        }
    }
    curved
}
