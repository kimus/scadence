use super::*;
use scadence_viewport::Mesh;

const BASE: &str = "// scadence-model:1\nconst width = 30;\nconst block = box({ at: [-5, 6, 8], size: [width, 20, 10] });\n";
const SIZE: [f64; 3] = [30., 20., 10.];
const MIN: [f64; 3] = [-5., 6., 8.];

fn volume(mesh: &Mesh) -> f64 {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let [a, b, c] = tri.map(|i| mesh.positions[i as usize].map(f64::from));
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.
        })
        .sum::<f64>()
        .abs()
}

fn cut(edges: &[BoxEdge]) -> String {
    let refs = edges
        .iter()
        .map(|edge| edge.reference("block"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "{BASE}const eased = chamfer(block, {{ edges: [{refs}], distance: 2 }});\nview({{ items: {{ block: {{ name: \"Eased block\", visible: false }} }} }});"
    )
}

fn render(source: &str) -> crate::Rendered {
    crate::render_model(source, None).result.unwrap()
}

#[test]
fn suppressed_treatment_preserves_its_binding_and_terminal_removal_is_safe() {
    let source = format!(
        "{}const eased=chamfer(block, {{ edges: [block.edge(\"top\", \"right\")], distance: 2 }});",
        BASE.replace("width = 30", "width = 1")
    );
    let failed = render(&source);
    assert!(failed.step_issues.contains_key("eased"));
    assert!(failed.failed_bodies.contains("block") && failed.bodies.is_empty());
    let model = read(&source).unwrap();
    assert!(model.removable_treatment("eased").is_some());
    let (span, replacement) = model.treatment_toggle(&source, "eased").unwrap();
    let mut suppressed = source.clone();
    suppressed.replace_range(span, &replacement);
    let recovered = render(&suppressed);
    assert!(recovered.step_issues.is_empty());
    assert_eq!(recovered.bodies[0].0, "block");
    assert!((volume(&recovered.bodies[0].1) - 200.).abs() < 1e-6);
    let model = read(&suppressed).unwrap();
    let (span, replacement) = model.treatment_toggle(&suppressed, "eased").unwrap();
    let mut resumed = suppressed.clone();
    resumed.replace_range(span, &replacement);
    assert_eq!(resumed, source);
    let dependent = format!(
        "{suppressed}\nconst cutter = box({{ at: [-5,6,8], size: [0.5,2,2] }});\nconst cut = subtract(eased,cutter);"
    );
    assert!(
        read(&dependent)
            .unwrap()
            .removable_treatment("eased")
            .is_none()
    );
    assert!(render(&dependent).step_issues.is_empty());
}

#[test]
fn twelve_edge_orientations_have_equal_measured_setback() {
    let mut count = 0;
    for (i, a) in BoxFace::ALL.into_iter().enumerate() {
        for b in BoxFace::ALL.into_iter().skip(i + 1) {
            let Some(edge) = BoxEdge::new(a, b) else {
                continue;
            };
            count += 1;
            let source = cut(&[edge]);
            let result = render(&source);
            let [(id, mesh)] = result.bodies.as_slice() else {
                panic!("{} {:?}", result.diagnostics, result.step_issues)
            };
            assert_eq!(id, "block");
            let [(x, sa), (y, sb)] = [a, b].map(BoxFace::orientation);
            let z = 3 - x - y;
            assert!(
                (volume(mesh) - (6000. - 2. * SIZE[z])).abs() < 1e-3,
                "{a:?}, {b:?}"
            );
            for (shift_x, shift_y) in [(0., 2.), (2., 0.)] {
                let mut p = MIN;
                p[x] += if sa > 0 { SIZE[x] - shift_x } else { shift_x };
                p[y] += if sb > 0 { SIZE[y] - shift_y } else { shift_y };
                assert!(
                    mesh.positions.iter().any(|q| q.map(f64::from) == p),
                    "{a:?}, {b:?} missing {p:?}"
                );
            }
        }
    }
    assert_eq!(count, 12);
}

#[test]
fn multiple_edges_use_the_same_box_and_follow_resizes() {
    use BoxFace::*;
    let e = |a, b| BoxEdge::new(a, b).unwrap();
    let adjacent = cut(&[e(Top, Front), e(Top, Right)]);
    let opposing = cut(&[e(Top, Front), e(Top, Back)]);
    for (source, expected) in [
        (adjacent.as_str(), 6000. - 2. * (30. + 20.) + 8. / 3.),
        (&opposing, 6000. - 4. * 30.),
    ] {
        assert!((volume(&render(source).bodies[0].1) - expected).abs() < 1e-3);
    }
    let resized = adjacent.replace("width = 30", "width = 40");
    let model = super::read(&resized).unwrap();
    let feature = model.feature("block").unwrap();
    assert_eq!(
        (
            feature.binding.as_str(),
            feature.body.name.as_str(),
            feature.body.hidden
        ),
        ("eased", "Eased block", true)
    );
    assert!(!feature.has_box_faces());
    assert!(
        (volume(&render(&resized).bodies[0].1) - (8000. - 2. * (40. + 20.) + 8. / 3.)).abs() < 1e-3
    );
    let extended = adjacent
        .replace(
            "const eased",
            "const tall = extrude(block.face(\"top\"), { distance: 5 });\nconst eased",
        )
        .replace("chamfer(block", "chamfer(tall")
        .replace("block.edge", "tall.edge");
    assert!(
        (volume(&render(&extended).bodies[0].1) - (9000. - 2. * (30. + 20.) + 8. / 3.)).abs()
            < 1e-3
    );
}

#[test]
fn invalid_edges_are_rejected_and_invalid_setbacks_block_dependents_only() {
    use BoxFace::*;
    let source = cut(&[BoxEdge::new(Top, Front).unwrap()]);
    for reference in [
        "block.edge(\"top\", \"bottom\")",
        "other.edge(\"top\", \"front\")",
        "block.edge(\"left\", \"strange\")",
        "block.edge(\"top\", \"front\"), block.edge(\"front\", \"top\")",
        "",
    ] {
        assert!(
            super::read(&source.replace("block.edge(\"top\", \"front\")", reference)).is_err(),
            "{reference}"
        );
    }
    for value in ["0", "-1", "5", "1/0"] {
        let invalid = source.replace("distance: 2", &format!("distance: {value}"))
            + "\nconst independent = box({ size: [4, 4, 4] });\nconst {negative, positive} = split(eased, plane({ point: [0, 0, 10], normal: [0, 0, 1] }));";
        let result = render(&invalid);
        assert!(!result.step_issues["eased"].blocked);
        assert!(result.step_issues["eased"].message.contains("Chamfer"));
        assert!(result.step_issues["positive"].blocked);
        assert_eq!(result.bodies.len(), 1);
        assert_eq!(result.bodies[0].0, "independent");
    }
}
