use super::*;
pub(crate) mod slots;
pub use slots::{SlotEnd, SlotRim, SlotRimRef};

// A named rim follows the original rounded blank, not tessellation indices.
pub fn top_rim_blank<'a>(
    model: &'a Model,
    mut feature: &'a Feature,
) -> Option<(&'a Feature, &'a str)> {
    loop {
        match &feature.geometry {
            Geometry::Boolean {
                op: SolidOperation::Subtract,
                target,
                removed: false,
                ..
            }
            | Geometry::RimTreatment { target, .. }
            | Geometry::SeamTreatment { target, .. } => {
                feature = model.by_binding(target)?;
            }
            Geometry::EdgeTreatment {
                kind: EdgeTreatment::Fillet,
                target,
                edges,
                ..
            } if edges.len() == 4
                && edges
                    .iter()
                    .all(|edge| edge.faces().iter().all(|face| face.orientation().0 != 2)) =>
            {
                return Some((feature, target));
            }
            _ => return None,
        }
    }
}

pub(crate) fn dimensions(
    model: &Model,
    source: &str,
    target: &str,
) -> Option<(String, String, String)> {
    let (blank, box_binding) = top_rim_blank(model, model.by_binding(target)?)?;
    let box_ = box_face::extents(model, source, box_binding)?;
    let Geometry::EdgeTreatment { amount, .. } = &blank.geometry else {
        return None;
    };
    Some((
        box_.at[2].clone(),
        box_.size[2].clone(),
        source[amount.clone()].to_owned(),
    ))
}

pub(super) fn emit(
    model: &Model,
    source: &str,
    target: &str,
    amount: &Range<usize>,
    kind: EdgeTreatment,
) -> String {
    let (_, box_binding) = top_rim_blank(model, model.by_binding(target).unwrap()).unwrap();
    let b = box_face::extents(model, source, box_binding).unwrap();
    let (_, _, corner) = dimensions(model, source, target).unwrap();
    let [x, y, z] = b.at;
    let [w, depth, h] = b.size;
    let amount = &source[amount.clone()];
    let (steps, inset) = profile(kind);
    let faces = ring_faces(4 * (fillet::SEGMENTS + 1), steps + 2);
    // Reuse the vertical fillet's quarter-arc tessellation, so the clip and the blank agree.
    let units: Vec<_> = (0..=fillet::SEGMENTS)
        .map(|i| {
            let [u, v, _] = fillet::unit([fillet::SEGMENTS - i, i, 0]);
            [u, v]
        })
        .collect();
    format!(
        "x0={x}; y0={y}; z0={z}; w={w}; depth={depth}; h={h}; r0={corner}; d={amount};
        units={units:?};
        centers=[[x0+w-r0,y0+depth-r0],[x0+r0,y0+depth-r0],[x0+r0,y0+r0],[x0+w-r0,y0+r0]];
        intersection() {{
            scadence_body_{target}();
            polyhedron(points=[
                for(level=[0:{}]) let(t=max(0,(level-1)/{steps}),
                    z=level==0 ? z0-0.0001 : z0+h-d+d*t+0.00001,
                    radius=r0-({inset})+(1-t)*0.0001)
                for(q=[0:3], a=units)
                let(v=q==0 ? a : q==1 ? [-a[1],a[0]] : q==2 ? -a : [a[1],-a[0]])
                [centers[q][0]+radius*v[0], centers[q][1]+radius*v[1], z]
            ], faces={faces:?});
        }}",
        steps + 1
    )
}

fn profile(kind: EdgeTreatment) -> (usize, &'static str) {
    match kind {
        EdgeTreatment::Chamfer => (1, "d*t"),
        EdgeTreatment::Fillet => (8, "d*(1-sqrt(max(0,1-t*t)))"),
    }
}

pub(super) fn ring_faces(n: usize, layers: usize) -> Vec<Vec<usize>> {
    let mut faces = vec![(0..n).collect()];
    for level in 0..layers - 1 {
        for i in 0..n {
            let a = level * n + i;
            let b = level * n + (i + 1) % n;
            faces.push(vec![a, a + n, b + n, b]);
        }
    }
    faces.push(((layers - 1) * n..layers * n).rev().collect());
    faces
}
