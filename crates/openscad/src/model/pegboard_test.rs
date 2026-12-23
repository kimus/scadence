use std::collections::{BTreeMap, BTreeSet};

use scadence_viewport::Mesh;

const EXAMPLE: &str = include_str!("../../../../.data/example/skadis-pegboard.scadence");

#[test]
fn pegboard_widens_and_adds_ten_open_through_slots() {
    for columns in [5, 6] {
        let mut source = EXAMPLE.to_owned();
        let original = super::read(EXAMPLE).unwrap();
        let input = &original.exposed_parameters[0];
        assert_eq!(input.binding, "holes_x");
        if let Some(value) = input.edit(&columns.to_string()).unwrap() {
            source.replace_range(input.literal.clone(), &value);
        }
        let model = super::read(&source).unwrap();
        let board = model.feature("panel").unwrap();
        assert_eq!(board.binding, "board");
        assert_eq!(board.body.name, "SKÅDIS-style pegboard");
        for id in ["shiftedRows", "unshiftedRows"] {
            assert!(model.feature(id).unwrap().body.hidden);
        }
        let output = crate::render_model(&source, None).result.unwrap();
        assert_eq!(output.bodies.len(), 3);
        let mesh = &output
            .bodies
            .iter()
            .find(|(id, _)| id == "panel")
            .unwrap()
            .1;
        let min_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .reduce(f32::min)
            .unwrap();
        let max_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .reduce(f32::max)
            .unwrap();
        assert_eq!(max_x - min_x, (columns * 40) as f32);
        for z in [0., 5.] {
            assert_eq!(
                face_loops(mesh, z),
                columns * 10 + 1,
                "one outer rim and one loop per slot"
            );
        }
        for row in 0..10 {
            for col in 0..columns {
                let x = (10 + 40 * col + if row % 2 == 0 { 20 } else { 0 }) as f32;
                let y = (10 + 20 * row) as f32;
                assert!(!vertical_ray_hits(mesh, [x, y]), "blocked slot at {x}, {y}");
                assert!(
                    vertical_ray_hits(mesh, [x + 5., y]),
                    "missing panel material at {x}, {y}"
                );
            }
        }
    }
}

fn face_loops(mesh: &Mesh, z: f32) -> usize {
    let mut edges = BTreeMap::new();
    for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
        let vertices = [a, b, c].map(|i| mesh.positions[i as usize]);
        if vertices.iter().any(|p| p[2] != z) {
            continue;
        }
        // Mesh vertices may be duplicated across faces; compare position, not index.
        let [a, b, c] =
            vertices.map(|[x, y, _]| [x, y].map(|v| if v == 0. { 0 } else { v.to_bits() }));
        for mut edge in [[a, b], [b, c], [c, a]] {
            edge.sort_unstable();
            *edges.entry(edge).or_insert(0) += 1;
        }
    }
    let mut neighbors = BTreeMap::<_, Vec<_>>::new();
    for ([a, b], count) in edges {
        if count == 1 {
            neighbors.entry(a).or_default().push(b);
            neighbors.entry(b).or_default().push(a);
        }
    }
    assert!(neighbors.values().all(|points| points.len() == 2));
    let mut seen = BTreeSet::new();
    let mut loops = 0;
    for &start in neighbors.keys() {
        if seen.contains(&start) {
            continue;
        }
        loops += 1;
        let mut pending = vec![start];
        while let Some(p) = pending.pop() {
            if seen.insert(p) {
                pending.extend(&neighbors[&p]);
            }
        }
    }
    loops
}

fn vertical_ray_hits(mesh: &Mesh, [x, y]: [f32; 2]) -> bool {
    mesh.indices.as_chunks::<3>().0.iter().any(|&tri| {
        let [a, b, c] = tri.map(|i| mesh.positions[i as usize]);
        let cross = |a: [f32; 3], b: [f32; 3], [x, y]: [f32; 2]| {
            (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
        };
        if cross(a, b, [c[0], c[1]]).abs() < 1e-6 {
            return false;
        }
        let sides = [
            cross(a, b, [x, y]),
            cross(b, c, [x, y]),
            cross(c, a, [x, y]),
        ];
        sides.iter().all(|&s| s >= 0.) || sides.iter().all(|&s| s <= 0.)
    })
}
