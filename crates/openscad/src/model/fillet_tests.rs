use super::*;
use scadence_viewport::Mesh;
use std::f64::consts::PI;

const LO: [f64; 3] = [-5., 6., 8.];
const SIZE: [f64; 3] = [30., 20., 10.];
const R: f64 = 2.;

fn source(edges: &[BoxEdge]) -> String {
    let edges = edges
        .iter()
        .map(|edge| edge.reference("block"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{HEADER}\nconst width = 30;\nconst rounding = 2;\nconst block = box({{ at: [-5, 6, 8], size: [width, 20, 10] }});\nconst eased = fillet(block, {{ edges: [{edges}], radius: rounding }});\nview({{ items: {{ block: {{ name: \"Rounded\", visible: false }} }} }});"
    )
}

fn render(source: &str) -> crate::Rendered {
    crate::render_model(source, None).result.unwrap()
}

fn mesh(rendered: &crate::Rendered) -> &Mesh {
    let [(id, mesh)] = rendered.bodies.as_slice() else {
        panic!("expected one mesh: {:?}", rendered.step_issues)
    };
    assert_eq!(id, "block");
    mesh
}

fn volume_and_closed(mesh: &Mesh) -> f64 {
    let mut edges = BTreeMap::new();
    let volume: f64 = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| mesh.positions[i as usize]);
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let u = u.map(|x| (x * 1e5).round() as i64);
                let v = v.map(|x| (x * 1e5).round() as i64);
                if u != v {
                    *edges.entry([u.min(v), u.max(v)]).or_insert(0) += 1;
                }
            }
            let [a, b, c] = [a, b, c].map(|p| p.map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.
        })
        .sum();
    assert!(
        edges.values().all(|count| *count == 2),
        "unclosed triangle boundary"
    );
    volume.abs()
}

fn edges() -> Vec<BoxEdge> {
    BoxFace::ALL
        .into_iter()
        .enumerate()
        .flat_map(|(i, a)| {
            BoxFace::ALL
                .into_iter()
                .skip(i + 1)
                .filter_map(move |b| BoxEdge::new(a, b))
        })
        .collect()
}

#[test]
fn one_edge_rounds_in_all_twelve_orientations() {
    for edge in edges() {
        let [(a, sa), (b, sb)] = edge.faces().map(BoxFace::orientation);
        let c = 3 - a - b;
        let rounded = render(&source(&[edge]));
        let mesh = mesh(&rounded);
        assert!(
            (volume_and_closed(mesh) - (6000. - (1. - PI / 4.) * R * R * SIZE[c])).abs() < 0.3,
            "{edge:?}"
        );
        let [x, y] = [(a, sa), (b, sb)].map(|(i, sign)| {
            if sign < 0 {
                LO[i] + R
            } else {
                LO[i] + SIZE[i] - R
            }
        });
        let mut samples = 0;
        for p in &mesh.positions {
            let p = p.map(f64::from);
            if (p[a] - x) * f64::from(sa) > 1e-5 && (p[b] - y) * f64::from(sb) > 1e-5 {
                assert!(((p[a] - x).hypot(p[b] - y) - R).abs() < 1e-4, "{p:?}");
                samples += 1;
            }
        }
        assert!(samples >= 15, "missing round on {edge:?}");
    }
}

#[test]
fn closed_round_box_joins_cylinders_to_octants_and_resizes() {
    let source = source(&edges());
    let model = super::read(&source).unwrap();
    let result = model.feature("block").unwrap();
    assert_eq!(
        (
            result.binding.as_str(),
            result.body.name.as_str(),
            result.body.hidden
        ),
        ("eased", "Rounded", true)
    );
    assert!(!result.has_box_faces());
    for width in [30., 40.] {
        let rounded = render(&source.replace("width = 30", &format!("width = {width}")));
        let mesh = mesh(&rounded);
        let [a, b, c] = [width, 20., 10.].map(|s| s - 2. * R);
        let expected = a * b * c
            + 2. * R * (a * b + a * c + b * c)
            + PI * R * R * (a + b + c)
            + 4. / 3. * PI * R.powi(3);
        let actual = volume_and_closed(mesh);
        assert!((actual - expected).abs() < 2., "{actual} vs {expected}");
        let mut seam = 0;
        for p in &mesh.positions {
            let p = p.map(f64::from);
            let x = LO[0] + R - p[0];
            let y = LO[1] + R - p[1];
            let z = LO[2] + R - p[2];
            if x > 1e-5 && y > 1e-5 && z > -1e-5 {
                assert!(((x * x + y * y + z * z).sqrt() - R).abs() < 1e-4, "{p:?}");
                seam += usize::from(z.abs() < 1e-5);
            }
        }
        assert!(seam >= 15, "missing matched quarter-circle boundary");
    }
}

#[test]
fn invalid_corner_selection_and_radius_are_reported() {
    use BoxFace::*;
    let edge = |a, b| BoxEdge::new(a, b).unwrap();
    let bad = source(&[edge(Top, Front), edge(Top, Right)]);
    assert!(
        super::read(&bad)
            .unwrap_err()
            .contains("right · front · top")
    );
    let star = source(&[edge(Top, Front), edge(Top, Right), edge(Front, Right)]);
    assert!(volume_and_closed(mesh(&render(&star))) < 6000.);
    let opposite = source(&[edge(Top, Front), edge(Top, Back)]);
    assert!(volume_and_closed(mesh(&render(&opposite))) < 6000.);
    let invalid_radii = ["0", "-1", "5", "1/0"]
        .map(|value| star.replace("rounding = 2", &format!("rounding = {value}")));
    for invalid in invalid_radii
        .into_iter()
        .chain([star.replace("width = 30", "width = 4")])
    {
        let invalid = invalid
            + "\nconst other = box({ size: [4, 4, 4] });\nconst {negative, positive} = split(eased, plane({ point: [0, 0, 10], normal: [0, 0, 1] }));";
        let result = render(&invalid);
        assert!(
            result.step_issues["eased"]
                .message
                .contains("Fillet [eased]: Radius")
        );
        assert!(result.step_issues["positive"].blocked);
        assert_eq!(result.bodies.len(), 1);
        assert_eq!(result.bodies[0].0, "other");
    }
}
