use std::{fmt::Write as _, sync::LazyLock};

use super::{BoxFace, box_face::Extents};

pub(super) const SEGMENTS: usize = 16;

pub(super) fn unit(p: [usize; 3]) -> [f64; 3] {
    let length = (p.iter().map(|n| n * n).sum::<usize>() as f64).sqrt();
    p.map(|x| x as f64 / length)
}

/// The quarter-circle and octant use the same normalized octahedron grid, so
/// their tessellated boundaries meet without gaps at the corner setback.
pub(super) fn edge_polygon() -> &'static str {
    static POLYGON: LazyLock<String> = LazyLock::new(|| {
        let mut points = String::from("[[-1,-1],[1,-1],");
        for i in 0..=SEGMENTS {
            let [x, y, _] = unit([i, SEGMENTS - i, 0]);
            // Keep the arc coordinates relative to the center, as for the octant.
            write!(points, "[1-({x}),1-({y})],").unwrap();
        }
        points.push_str("[-1,1]]");
        points
    });
    &POLYGON
}

pub(super) fn emit_corner(code: &mut String, box_: &Extents, faces: [BoxFace; 3], radius: &str) {
    let origin: [String; 3] = std::array::from_fn(|i| {
        let p = &box_.at[i];
        if faces[i].orientation().1 < 0 {
            format!("({p})")
        } else {
            format!("({p})+({})", box_.size[i])
        }
    });
    let signs = faces.map(|face| if face.orientation().1 < 0 { "1" } else { "-1" });
    write!(
        code,
        "translate([{}]) scale([{}]) scadence_fillet_corner({radius}); ",
        origin.join(","),
        signs.join(",")
    )
    .unwrap();
}

pub(super) fn corner_module() -> &'static str {
    static MODULE: LazyLock<String> = LazyLock::new(|| {
        let n = SEGMENTS;
        let mut vertices = Vec::new();
        let mut indices = [[0; SEGMENTS + 1]; SEGMENTS + 1];
        for (i, row) in indices.iter_mut().enumerate() {
            for (j, index) in row.iter_mut().enumerate().take(n - i + 1) {
                *index = vertices.len();
                vertices.push([i, j, n - i - j]);
            }
        }
        let origin = vertices.len();
        let mut faces = Vec::new();
        let mut triangle = |a: usize, b: usize, c: usize| {
            // OpenSCAD polyhedron faces are clockwise from outside.
            faces.push([a, c, b]);
            for [from, to] in [[a, b], [b, c], [c, a]] {
                if (0..3).any(|axis| vertices[from][axis] == 0 && vertices[to][axis] == 0) {
                    faces.push([from, to, origin]);
                }
            }
        };
        for i in 0..n {
            for j in 0..n - i {
                let a = indices[i][j];
                let b = indices[i + 1][j];
                let c = indices[i][j + 1];
                triangle(a, b, c);
                if i + j + 1 < n {
                    triangle(b, indices[i + 1][j + 1], c);
                }
            }
        }
        let mut points = vertices.into_iter().map(unit).collect::<Vec<_>>();
        points.push([0.; 3]);
        // Transform the octant outward from [r,r,r]. The cutter is the rest of
        // that corner cell, extended outside the box on its three outer sides.
        format!(
            "module scadence_fillet_corner(r) {{ scale([r,r,r]) difference() {{ translate([-1,-1,-1]) cube([2,2,2]); translate([1,1,1]) scale([-1,-1,-1]) polyhedron(points={points:?},faces={faces:?}); }} }} "
        )
    });
    &MODULE
}
