//! Extend a finished planar cap without rebuilding an earlier sketch profile.
use super::{BoxFace, SolidExtrudeMode, face, rim};
use scadence_viewport::Mesh;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn emit(
    target: &str,
    mesh: &Mesh,
    face: BoxFace,
    distance: f64,
    mode: SolidExtrudeMode,
) -> Result<String, String> {
    let sign = match face {
        BoxFace::Top => 1.,
        BoxFace::Bottom => -1.,
        _ => return Err("Extrude of a finished sketch body needs a top or bottom cap".into()),
    };
    if mesh.is_empty()
        || !distance.is_finite()
        || distance == 0.
        || (mode == SolidExtrudeMode::New && distance < 0.)
    {
        return Err("Cap Extrude needs a nonzero distance, positive for New Body".into());
    }
    let (lo, hi) = mesh.positions.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(lo, hi), p| {
            (
                std::array::from_fn(|i| lo[i].min(f64::from(p[i]))),
                std::array::from_fn(|i| hi[i].max(f64::from(p[i]))),
            )
        },
    );
    let z = if sign > 0. { hi[2] } else { lo[2] };
    let (segments, tolerance) = rim::slots::cap_segments(mesh, z);
    let mut paths = loops(&segments)
        .filter(|paths| face::one_connected_profile(paths))
        .ok_or("Selected face no longer matches one connected finished cap")?;
    if distance.abs() <= tolerance || (distance < 0. && hi[2] - lo[2] + distance <= tolerance) {
        return Err("Push must leave some thickness; a cap move must exceed mesh tolerance".into());
    }
    if distance < 0. {
        // Cut the actual body back to the new plane, leaving its other faces unchanged.
        let stop = z + sign * distance;
        let origin = [
            lo[0] - 1.,
            lo[1] - 1.,
            if sign > 0. { lo[2] - 1. } else { stop },
        ];
        let size = [
            hi[0] - lo[0] + 2.,
            hi[1] - lo[1] + 2.,
            if sign > 0. {
                stop - lo[2] + 1.
            } else {
                hi[2] - stop + 1.
            },
        ];
        return Ok(format!(
            "intersection() {{ scadence_body_{target}(); translate({origin:?}) cube({size:?}); }}"
        ));
    }
    // Normalize path winding: counter-clockwise exterior, clockwise holes.
    let reverse = paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let nesting = paths
                .iter()
                .enumerate()
                .filter(|(j, other)| *j != i && face::contains(other, path[0]))
                .count();
            let area: f64 = path
                .iter()
                .zip(path.iter().cycle().skip(1))
                .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
                .sum();
            (area > 0.) != nesting.is_multiple_of(2)
        })
        .collect::<Vec<_>>();
    for (p, reverse) in paths.iter_mut().zip(reverse) {
        if reverse {
            p.reverse();
        }
    }
    let base = z.min(z + sign * distance);
    let polygon = face::polygon(&paths);
    let extension =
        format!("translate([0,0,{base}]) linear_extrude(height={distance}) {{ {polygon} }}");
    Ok(if mode == SolidExtrudeMode::Add {
        format!("union() {{ scadence_body_{target}(); {extension} }}")
    } else {
        extension
    })
}

/// The cap has already been triangulated. Only its perimeter edges survive
/// `cap_segments`; trace closed rings without relying on triangle ordering.
fn loops(segments: &[[[f64; 3]; 2]]) -> Option<Vec<Vec<face::Point>>> {
    type Key = [u64; 2];
    let key = |[x, y, _]: [f64; 3]| [x, y].map(|v| if v == 0. { 0 } else { v.to_bits() });
    let mut adjacent = BTreeMap::<Key, Vec<Key>>::new();
    for [a, b] in segments {
        let (a, b) = (key(*a), key(*b));
        if a == b {
            return None;
        }
        adjacent.entry(a).or_default().push(b);
        adjacent.entry(b).or_default().push(a);
    }
    if adjacent.is_empty() || adjacent.values().any(|n| n.len() != 2 || n[0] == n[1]) {
        return None;
    }
    let mut remaining = adjacent.keys().copied().collect::<BTreeSet<_>>();
    let mut paths = Vec::new();
    while let Some(start) = remaining.first().copied() {
        let (mut current, mut previous) = (start, None);
        let mut path = Vec::new();
        loop {
            if !remaining.remove(&current) {
                return None;
            }
            path.push(current.map(f64::from_bits));
            let next = adjacent[&current]
                .iter()
                .copied()
                .find(|p| Some(*p) != previous)?;
            if next == start {
                break;
            }
            previous = Some(current);
            current = next;
        }
        if path.len() < 3 {
            return None;
        }
        paths.push(path);
    }
    Some(paths)
}
