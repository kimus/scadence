use std::collections::{BTreeMap, BTreeSet};

use scadence_viewport::Mesh;

const EXAMPLE: &str = include_str!("../../../../examples/skadis-pegboard.scadence");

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

#[test]
fn top_rim_treatments_preserve_the_pegboard_openings() {
    let source = include_str!("../../../../examples/pegboard-ui.scadence");
    let (geometry, view) = source.split_once("view(").unwrap();
    for (call, field) in [("chamfer", "distance"), ("fillet", "radius")] {
        let source = format!(
            "{geometry}const treated = {call}(result_2, {{ rim: \"top\", {field}: 1 }});\nview({view}"
        );
        let output = crate::render_model(&source, None).result.unwrap();
        assert!(output.step_issues.is_empty() && output.diagnostics.is_empty());
        let mesh = &output
            .bodies
            .iter()
            .find(|(id, _)| id == "body_1")
            .unwrap()
            .1;
        assert_eq!(face_loops(mesh, 4.), 51);
        assert_eq!(face_loops(mesh, 0.), 51);
        for (height, expected) in [(0., -100.), (4., -99.)] {
            let min = mesh
                .positions
                .iter()
                .filter(|p| p[2] == height)
                .map(|p| p[0])
                .reduce(f32::min)
                .unwrap();
            assert!((min - expected).abs() < 1e-4, "{call}: {min} at {height}");
        }
        assert!(!vertical_ray_hits(mesh, [-90., -90.]));
    }
}

#[test]
fn slot_rim_treatments_follow_one_pattern_instance() {
    let (geometry, view) = include_str!("../../../../examples/pegboard-ui.scadence")
        .split_once("view(")
        .unwrap();
    let source =
        format!("{geometry}const outer = chamfer(result_2, {{ rim: \"top\", distance: 1 }});\n");
    for (call, field) in [("chamfer", "distance"), ("fillet", "radius")] {
        let edited = format!(
            "{source}const lip = {call}(outer, {{ rim: {{ cut: result_2, index: [1, 0] }}, {field}: 0.6 }});\nview({view}"
        );
        for offset in [0., 2.] {
            let edited = edited.replace("at: [-90, -90]", &format!("at: [{}, -90]", -90. + offset));
            let result = crate::render_model(&edited, None).result.unwrap();
            assert!(result.step_issues.is_empty());
            let mesh = &result
                .bodies
                .iter()
                .find(|(id, _)| id == "body_1")
                .unwrap()
                .1;
            assert_eq!(face_loops(mesh, 4.), 51);
            let slot_lip = [-52.8 + offset, -90.];
            assert!(
                !cap_hits(mesh, slot_lip, 4.),
                "{call}: selected opening should widen"
            );
            assert!(
                cap_hits(mesh, slot_lip, 0.),
                "back opening should stay the same"
            );
            assert!(
                cap_hits(mesh, [-92.8 + offset, -90.], 4.),
                "neighboring slot should stay the same"
            );
        }
        let missing = edited.replace("index: [1, 0]", "index: [10, 0]");
        let result = crate::render_model(&missing, None).result.unwrap();
        assert!(
            result.step_issues["lip"]
                .message
                .contains("no longer matches")
        );
    }
}

#[test]
fn one_straight_seam_treatments_survive_resize_and_reopen() {
    check_one_straight_seam("chamfer", "distance");
    check_one_straight_seam("fillet", "radius");
}

fn check_one_straight_seam(kind: &str, property: &str) {
    let (geometry, view) = include_str!("../../../../examples/pegboard-ui.scadence")
        .split_once("view(")
        .unwrap();
    let treatment =
        format!("const local = {kind}(result_2, {{ seam: [\"top\", \"front\"], {property}: 1 }});");
    for (front, depth) in [(-100., 200.), (-104., 204.)] {
        let geometry = geometry.replace(
            "[-100, -100, 0], size: [200, 200, 4]",
            &format!("[-100, {front}, 0], size: [220, {depth}, 4]"),
        );
        let source = format!("{geometry}{treatment}\nview({view}");
        let result = crate::render_model(&source, None).result.unwrap();
        assert!(
            result.step_issues.is_empty() && result.diagnostics.is_empty(),
            "{:?}",
            result.step_issues
        );
        let mesh = &result
            .bodies
            .iter()
            .find(|(id, _)| id == "body_1")
            .unwrap()
            .1;
        assert!(!cap_hits(mesh, [0., front + 0.5], 4.));
        assert!(cap_hits(mesh, [0., front + 1.1], 4.));
        assert!(cap_hits(mesh, [0., front + 0.5], 0.));
        assert!(cap_hits(mesh, [0., 99.5], 4.));
        assert!(
            cap_hits(mesh, [-95., front + 0.3], 4.),
            "neighboring rounded corner stays intact"
        );
        assert_eq!(face_loops(mesh, 4.), 51);
        let diagonal = 1. - std::f32::consts::FRAC_1_SQRT_2;
        let rounded = mesh.positions.iter().any(|p| {
            (p[1] - (front + diagonal)).abs() < 1e-4 && (p[2] - (4. - diagonal)).abs() < 1e-4
        });
        assert_eq!(rounded, kind == "fillet");
    }
    for (side, p, untouched) in [
        ("back", [0., 99.5], [0., -99.5]),
        ("left", [-99.5, 0.], [99.5, 0.]),
        ("right", [99.5, 0.], [-99.5, 0.]),
    ] {
        let source = format!(
            "{geometry}{}\nview({view}",
            treatment.replace("front", side)
        );
        let result = crate::render_model(&source, None).result.unwrap();
        assert!(result.step_issues.is_empty() && result.diagnostics.is_empty());
        let mesh = &result
            .bodies
            .iter()
            .find(|(id, _)| id == "body_1")
            .unwrap()
            .1;
        assert!(
            !cap_hits(mesh, p, 4.) && cap_hits(mesh, untouched, 4.),
            "{side}"
        );
    }
    let interrupted = format!(
        "{geometry}const notch = box({{ at: [-2,-103,-1], size: [4,8,7] }});\nconst notched = subtract(result_2, notch);\n{}\nview({view}",
        treatment.replace("(result_2,", "(notched,")
    );
    let result = crate::render_model(&interrupted, None).result.unwrap();
    assert!(
        result.step_issues["local"]
            .message
            .contains("no longer matches")
    );
}

#[test]
fn one_slot_end_follows_pattern_resize_without_treating_the_sides() {
    let (geometry, view) = include_str!("../../../../examples/pegboard-ui.scadence")
        .split_once("view(")
        .unwrap();
    for (kind, property) in [("chamfer", "distance"), ("fillet", "radius")] {
        let treatment = format!(
            "const lip = {kind}(result_2, {{ rim: {{ cut: result_2, index: [1, 0], end: \"end\" }}, {property}: 0.6 }});"
        );
        for (spacing, length) in [(40., 15.), (41., 17.)] {
            let geometry = geometry
                .replace(
                    "x: { count: 5, spacing: 40",
                    &format!("x: {{ count: 5, spacing: {spacing}"),
                )
                .replace("length: 15", &format!("length: {length}"));
            let source = format!("{geometry}{treatment}\nview({view}");
            let result = crate::render_model(&source, None).result.unwrap();
            assert!(
                result.step_issues.is_empty() && result.diagnostics.is_empty(),
                "{kind}: {:?} {}",
                result.step_issues,
                result.diagnostics
            );
            let mesh = &result
                .bodies
                .iter()
                .find(|(id, _)| id == "body_1")
                .unwrap()
                .1;
            let x = -90. + spacing;
            let end = [x, -90. + length * 0.5 + 0.25];
            assert!(!cap_hits(mesh, end, 4.) && cap_hits(mesh, end, 0.));
            assert!(cap_hits(mesh, [x, -90. - length * 0.5 - 0.25], 4.));
            assert!(cap_hits(mesh, [x + 2.8, -90.], 4.));
            assert!(cap_hits(mesh, [-90., end[1]], 4.));
            assert_eq!(face_loops(mesh, 4.), 51);
        }
        let broken = format!(
            "{geometry}const notch = box({{ at: [-52,-83,-1], size: [4,3,7] }});\nconst altered = subtract(result_2, notch);\n{}\nview({view}",
            treatment.replace("(result_2,", "(altered,")
        );
        let result = crate::render_model(&broken, None).result.unwrap();
        assert!(
            result.step_issues["lip"]
                .message
                .contains("complete slot arc")
        );
    }
}

#[test]
fn chamfer_one_end_of_a_rotated_unpatterned_slot() {
    let source = r#"// scadence-model:1
const blank = box({ at: [0,0,0], size: [50,40,6] });
const panel = fillet(blank, { edges: [blank.edge("front","left"), blank.edge("front","right"), blank.edge("back","left"), blank.edge("back","right")], radius: 4 });
const outline = sketch({ drawings: [slot({ at: [22,18], width: 6, length: 18, angle: 30 })] });
const tool = extrude(outline, { distance: 8 });
const pocket = subtract(panel, tool);
const lip = chamfer(pocket, { rim: { cut: pocket, index: [0,0], end: "start" }, distance: 1 });
"#;
    let result = crate::render_model(source, None).result.unwrap();
    assert!(result.step_issues.is_empty() && result.diagnostics.is_empty());
    let mesh = &result
        .bodies
        .iter()
        .find(|(id, _)| id == "blank")
        .unwrap()
        .1;
    let u = [3_f32.sqrt() * 0.5, 0.5];
    let sample = |d: f32| [22. + d * u[0], 18. + d * u[1]];
    assert!(!cap_hits(mesh, sample(-9.5), 6.));
    assert!(cap_hits(mesh, sample(9.5), 6.) && cap_hits(mesh, sample(-9.5), 0.));
    assert_eq!(face_loops(mesh, 6.), 2);
}

#[test]
fn bevel_and_fillet_the_four_top_seams_of_a_slotted_sketch_extrusion() {
    let sketch = r#"// scadence-model:1
const slot_y = 12;
const outline = sketch({ drawings: {
    plate: rectangle({ at: [0,0], size: [40,25] }),
    opening: slot({ at: [20,slot_y], width: 6, length: 18, angle: 0 }),
} });
"#;
    let preview = crate::render_model(sketch, None).result.unwrap();
    let topo = preview.outline[0].topology.as_ref().unwrap();
    let region = topo.face_at([4., 4.]).unwrap();
    let paths = topo.boundary(&[region].into()).unwrap();
    let profile = super::face::selection_source("outline", &paths);
    let source = format!("{sketch}const body = extrude({profile}, {{ distance: 6 }});\n");
    let blank = crate::render_model(&source, None).result.unwrap();
    assert!(!blank.sketch_walls.contains_key("body"));
    let seams = blank.straight_seams["body"].iter().filter(|seam| {
        matches!(&seam.reference, super::SeamRef::Sketch { cap: super::BoxFace::Top, wall } if wall[0].starts_with("plate."))
    }).map(|seam| seam.reference.source()).collect::<Vec<_>>();
    assert_eq!(seams.len(), 4);
    for (tool, field) in [("chamfer", "distance"), ("fillet", "radius")] {
        let treatment = format!(
            "const finished = {tool}(body, {{ seams: [{}], {field}: 1.25 }});\n",
            seams.join(",")
        );
        let code = format!("{source}{treatment}");
        let out = crate::render_model(&code, None).result.unwrap();
        assert!(
            out.step_issues.is_empty() && out.diagnostics.is_empty(),
            "{tool}: {:?}",
            out.step_issues
        );
        let mesh = &out.bodies[0].1;
        for p in [[20., 0.4], [39.6, 12.], [20., 24.6], [0.4, 12.]] {
            assert!(!cap_hits(mesh, p, 6.) && cap_hits(mesh, p, 0.));
        }
        assert_eq!(face_loops(mesh, 6.), 2);
        assert!(!cap_hits(mesh, [20., 12.], 0.) && !cap_hits(mesh, [20., 12.], 6.));
        assert_eq!(out.slot_rims["body"].len(), 1);
        let rim = out.slot_rims["body"][0].reference.source();
        assert_eq!(rim, "{ extrusion: body, drawing: \"opening\" }");
        let both =
            format!("{code}const eased = {tool}(finished, {{ rim: {rim}, {field}: 0.6 }});\n");
        let inner = crate::render_model(&both, None).result.unwrap();
        assert!(
            inner.step_issues.is_empty() && inner.diagnostics.is_empty(),
            "{tool}: {:?}",
            inner.step_issues
        );
        let mesh = &inner.bodies[0].1;
        for (handles, distance, expected) in [
            ("\"right\", \"front\"", 3, ([0., -3., 0.], [43., 25., 6.])),
            ("\"top\"", 3, ([0., 0., 0.], [40., 25., 9.])),
            ("\"bottom\"", 2, ([0., 0., -2.], [40., 25., 6.])),
            (
                "{slot: \"opening\", side: \"end\"}",
                -2,
                ([0., 0., 0.], [40., 25., 6.]),
            ),
            (
                "{slot: \"opening\", side: \"left\"}",
                -1,
                ([0., 0., 0.], [40., 25., 6.]),
            ),
        ] {
            let moved = format!(
                "{both}const moved = moveFace(eased, {{ faces: [{handles}], distance: {distance} }});"
            );
            let result = crate::render_model(&moved, None).result.unwrap();
            assert!(
                result.step_issues.is_empty(),
                "{tool} {handles}: {:?}",
                result.step_issues
            );
            let moved = &result.bodies[0].1;
            assert_eq!(crate::mesh_bounds(moved), expected);
            let (lo, hi) = expected;
            // Neither the outside bevel nor the lip stays on the old placement plane.
            assert!(!cap_hits(moved, [20., lo[1] + 0.4], hi[2]));
            assert!(cap_hits(moved, [20., lo[1] + 0.4], lo[2]));
            assert_eq!(face_loops(moved, hi[2]), 2);
            assert!(!cap_hits(moved, [20., 15.3], hi[2]));
            if handles.ends_with("end\"}") {
                assert!(!cap_hits(moved, [30., 12.], lo[2]) && cap_hits(mesh, [30., 12.], 0.));
            }
        }
        let too_thin =
            format!("{both}const moved = moveFace(eased, {{ faces: [\"top\"], distance: -5 }});");
        let blocked = crate::render_model(&too_thin, None).result.unwrap();
        assert!(blocked.step_issues["moved"].message.contains("finish"));
        assert!(!cap_hits(mesh, [20., 15.3], 6.) && cap_hits(mesh, [20., 15.3], 0.));
        assert_eq!(face_loops(mesh, 6.), 2);
        let edge = inner.straight_seams["body"].iter().find(|seam| {
            matches!(&seam.reference, super::SeamRef::SketchCorner { walls } if walls[0][0]=="plate.bottom" && walls[1][0]=="plate.right")
        }).unwrap();
        assert!((edge.ends[0][2]).abs() < 1e-5 && edge.ends[1][2] < 6.);
        let corner = format!(
            "{both}const soften = {tool}(eased, {{ seam: {}, {field}: 0.75 }});\n",
            edge.reference.source()
        );
        let rounded_corner = crate::render_model(&corner, None).result.unwrap();
        assert!(
            rounded_corner.step_issues.is_empty() && rounded_corner.diagnostics.is_empty(),
            "{tool}: {:?}",
            rounded_corner.step_issues
        );
        let mesh = &rounded_corner.bodies[0].1;
        assert!(!cap_hits(mesh, [39.9, 0.1], 0.) && cap_hits(mesh, [39., 1.], 0.));
        assert_eq!(face_loops(mesh, 6.), 2);
        let interrupted = format!(
            "{both}const notch = box({{ at: [39,-1,2], size:[2,2,1] }});\nconst cut = subtract(eased, notch);\nconst soften = {tool}(cut, {{ seam: {}, {field}: 0.75 }});",
            edge.reference.source()
        );
        let broken = crate::render_model(&interrupted, None).result.unwrap();
        assert!(
            broken.step_issues["soften"]
                .message
                .contains("no longer matches")
        );
        let extended =
            format!("{both}const raised = extrude(eased.face(\"top\"), {{ distance: 3 }});\n");
        let raised = crate::render_model(&extended, None).result.unwrap();
        assert!(
            raised.step_issues.is_empty() && raised.diagnostics.is_empty(),
            "{tool}: {:?}",
            raised.step_issues
        );
        let mesh = &raised.bodies[0].1;
        assert_eq!(face_loops(mesh, 9.), 2);
        assert!(cap_hits(mesh, [4., 4.], 9.));
        assert!(!cap_hits(mesh, [20., 15.3], 9.) && !cap_hits(mesh, [20., 0.4], 9.));
        assert!(cap_hits(mesh, [20., 15.3], 0.) && cap_hits(mesh, [20., 0.4], 0.));
        assert!(mesh.positions.iter().any(|p| (p[2] - 4.75).abs() < 1e-5));
        let repl =
            format!("{extended}const lower = extrude(raised.face(\"top\"), {{ distance: -1 }});\n");
        let lower = crate::render_model(&repl, None).result.unwrap();
        assert!(lower.step_issues.is_empty(), "{:?}", lower.step_issues);
        assert_eq!(face_loops(&lower.bodies[0].1, 8.), 2);
        for (face, axis, sign, boundary) in [("right", 0, 1., 40.), ("front", 1, -1., 0.)] {
            let extended = format!(
                "{both}const wider = extrude(eased.face(\"{face}\"), {{ distance: 3 }});\n"
            );
            let wider = crate::render_model(&extended, None).result.unwrap();
            assert!(
                wider.step_issues.is_empty() && wider.diagnostics.is_empty(),
                "{tool} {face}: {:?}",
                wider.step_issues
            );
            let mesh = &wider.bodies[0].1;
            let limit = |mesh: &scadence_viewport::Mesh| {
                mesh.positions
                    .iter()
                    .map(|p| p[axis] * sign)
                    .fold(f32::NEG_INFINITY, f32::max)
            };
            let outer = limit(mesh);
            assert!((outer - (boundary * sign + 3.)).abs() < 1e-5);
            assert_eq!(face_loops(mesh, 6.), 2);
            assert!(!cap_hits(mesh, [20., 12.], 0.) && !cap_hits(mesh, [20., 15.3], 6.));
            assert!(
                mesh.positions
                    .iter()
                    .filter(|p| (p[axis] * sign - outer).abs() < 1e-5)
                    .all(|p| p[2] <= 4.75 + 1e-5)
            );
            let push = format!(
                "{both}const narrower = extrude(eased.face(\"{face}\"), {{ distance: -2 }});\n"
            );
            let narrower = crate::render_model(&push, None).result.unwrap();
            assert!(
                narrower.step_issues.is_empty() && narrower.diagnostics.is_empty(),
                "{tool} {face}: {:?}",
                narrower.step_issues
            );
            let mesh = &narrower.bodies[0].1;
            assert!((limit(mesh) - (boundary * sign - 2.)).abs() < 1e-5);
            assert_eq!(face_loops(mesh, 6.), 2);
        }
        let renamed = both
            .replace("opening:", "another:")
            .replace("opening.", "another.");
        let broken = crate::render_model(&renamed, None).result.unwrap();
        assert!(
            broken.step_issues["eased"]
                .message
                .contains("no longer matches")
        );
        let near_opening = crate::render_model(&code.replace("slot_y = 12", "slot_y = 4"), None)
            .result
            .unwrap();
        assert!(
            near_opening.step_issues["finished"]
                .message
                .contains("available setback")
        );
    }
}

#[test]
fn contour_treatments_follow_outer_and_inner_slot_rims_without_a_slot_reference() {
    let source = r#"// scadence-model:1
const radius = 4;
const outline = sketch({ drawings: { profile: slot({ at: [20,15], width: radius*2, length: 20, angle: 0 }) } });
const boss = extrude(outline, { distance: 8 });
"#;
    for (kind, field) in [("chamfer", "distance"), ("fillet", "radius")] {
        let outer = format!(
            "{source}const eased = {kind}(boss, {{ rim: {{face: \"top\", loop: \"outer\"}}, {field}: 1 }});\n"
        );
        let original = crate::render_model(source, None).result.unwrap();
        let result = crate::render_model(&outer, None).result.unwrap();
        assert!(
            result.step_issues.is_empty() && result.diagnostics.is_empty(),
            "{kind}: {:?} {}",
            result.step_issues,
            result.diagnostics
        );
        let mesh = &result.bodies[0].1;
        assert!(!cap_hits(mesh, [20., 18.5], 8.) && cap_hits(mesh, [20., 18.5], 0.));
        assert!(cap_hits(mesh, [20., 15.], 8.));
        let volume = crate::mesh_volume(mesh);
        assert!(volume > 0. && volume < crate::mesh_volume(&original.bodies[0].1));
        let edited = outer.replace("radius = 4", "radius = 5");
        let resized = crate::render_model(&edited, None).result.unwrap();
        assert!(
            resized.step_issues.is_empty() && crate::mesh_volume(&resized.bodies[0].1) > volume
        );
        let invalid = outer.replace(&format!("{field}: 1"), &format!("{field}: 4"));
        assert!(
            crate::render_model(&invalid, None)
                .result
                .unwrap()
                .step_issues
                .contains_key("eased")
        );

        let inner = format!(
            "{source}const blank = box({{ size: [40,30,6] }});\nconst opened = subtract(blank, boss);\nconst eased = {kind}(opened, {{ rim: {{face: \"top\", loop: \"inner\"}}, {field}: 1 }});\n"
        );
        let result = crate::render_model(&inner, None).result.unwrap();
        assert!(
            result.step_issues.is_empty() && result.diagnostics.is_empty(),
            "{kind}: {:?} {}",
            result.step_issues,
            result.diagnostics
        );
        let mesh = &result
            .bodies
            .iter()
            .find(|(id, _)| id == "blank")
            .unwrap()
            .1;
        assert!(!cap_hits(mesh, [20., 19.5], 6.) && cap_hits(mesh, [20., 19.5], 0.));
        assert_eq!(face_loops(mesh, 6.), 2);
    }
}

#[test]
fn contour_rims_work_on_a_non_horizontal_face_and_reject_non_square_walls() {
    let source = r#"// scadence-model:1
const blank = box({ size: [10,12,8] });
const eased = chamfer(blank, { rim: { face: "left", loop: "outer" }, distance: 1 });
"#;
    let output = crate::render_model(source, None).result.unwrap();
    assert!(output.step_issues.is_empty() && output.diagnostics.is_empty());
    let mesh = &output.bodies[0].1;
    let volume = crate::mesh_volume(mesh);
    assert!((930. ..950.).contains(&volume), "{volume}");
    assert!(
        mesh.positions
            .iter()
            .filter(|p| p[0].abs() < 1e-5)
            .all(|p| (1. ..=11.).contains(&p[1]) && (1. ..=7.).contains(&p[2]))
    );
    let repeated = format!(
        "{source}const next = fillet(eased, {{ rim: {{face: \"left\", loop: \"outer\"}}, radius: 0.5 }});"
    );
    let result = crate::render_model(&repeated, None).result.unwrap();
    assert!(
        result.step_issues["next"]
            .message
            .contains("perpendicular wall")
    );
}

#[test]
fn diagonal_cap_wall_seam_survives_subtract_and_follows_sketch_resize() {
    let drawing = r#"// scadence-model:1
const length = 24;
const outline = sketch({ drawings: {
    base: line({ from: [0,0], to: [length,0] }),
    diagonal: line({ from: [length,0], to: [0,length] }),
    side: line({ from: [0,length], to: [0,0] })
} });
"#;
    let sketch = crate::render_model(drawing, None).result.unwrap();
    let topology = sketch.outline[0].topology.as_ref().unwrap();
    let region = topology.face_at([4., 4.]).unwrap();
    let boundary = topology.boundary(&[region].into()).unwrap();
    let profile = super::face::selection_source("outline", &boundary);
    let source = format!(
        "{drawing}const prism = extrude({profile}, {{ distance: 6 }});\nconst hole = box({{ at: [3,3,-1], size: [4,4,8] }});\nconst panel = subtract(prism, hole);\n"
    );
    let input = crate::render_model(&source, None).result.unwrap();
    let seam = input.straight_seams["prism"]
        .iter()
        .find(|seam| {
            matches!(&seam.reference,
        super::SeamRef::Sketch { cap: super::BoxFace::Top, wall } if wall[0] == "diagonal.line")
        })
        .unwrap()
        .reference
        .source();
    for (kind, property) in [("chamfer", "distance"), ("fillet", "radius")] {
        let treatment =
            format!("const treated = {kind}(panel, {{ seam: {seam}, {property}: 1 }});\n");
        for length in [24., 28.] {
            let code = format!("{source}{treatment}")
                .replace("length = 24", &format!("length = {length}"));
            let out = crate::render_model(&code, None).result.unwrap();
            assert!(
                out.diagnostics.is_empty() && out.step_issues.is_empty(),
                "{kind}: {:?}",
                out.step_issues
            );
            let mesh = &out.bodies.iter().find(|(id, _)| id == "prism").unwrap().1;
            let m = length * 0.5;
            assert!(!cap_hits(mesh, [m, m - 0.5], 6.) && cap_hits(mesh, [m, m - 0.5], 0.));
            assert!(cap_hits(mesh, [m, m - 2.], 6.) && cap_hits(mesh, [0.25, m], 6.));
            assert!(!cap_hits(mesh, [5., 5.], 6.));
            assert_eq!(face_loops(mesh, 6.), 2);
        }
        let interrupted = format!(
            "{source}const notch = box({{ at: [11,11,-1], size: [4,4,8] }});\nconst notched = subtract(panel, notch);\n{}",
            treatment.replace("(panel,", "(notched,")
        );
        let out = crate::render_model(&interrupted, None).result.unwrap();
        assert!(
            out.step_issues["treated"]
                .message
                .contains("no longer matches")
        );
    }
}

#[test]
fn a_rectangular_hole_edge_follows_its_cutter_wall() {
    let source = r#"// scadence-model:1
const blank = box({ at: [0,0,0], size: [40,30,6] });
const cutter = box({ at: [10,8,-1], size: [8,6,8] });
const drilled = subtract(blank, cutter);
"#;
    for (kind, property) in [("chamfer", "distance"), ("fillet", "radius")] {
        let treatment = format!(
            "const finished = {kind}(drilled, {{ seam: [\"top\", {{ cut: drilled, face: \"front\" }}], {property}: 1 }});\n"
        );
        for (x, y, w, d) in [(10., 8., 8., 6.), (14., 11., 10., 5.)] {
            let source = format!("{source}{treatment}").replace(
                "[10,8,-1], size: [8,6,8]",
                &format!("[{x},{y},-1], size: [{w},{d},8]"),
            );
            let output = crate::render_model(&source, None).result.unwrap();
            assert!(
                output.diagnostics.is_empty() && output.step_issues.is_empty(),
                "{:?}",
                output.step_issues
            );
            let mesh = &output
                .bodies
                .iter()
                .find(|(id, _)| id == "blank")
                .unwrap()
                .1;
            assert!(!cap_hits(mesh, [x + w / 2., y - 0.5], 6.));
            assert!(cap_hits(mesh, [x + w / 2., y - 0.5], 0.));
            assert!(
                cap_hits(mesh, [x + w / 2., y + d + 0.5], 6.)
                    && cap_hits(mesh, [x - 0.5, y + d / 2.], 6.)
            );
            assert!(
                cap_hits(mesh, [x + w + 0.25, y - 0.25], 6.),
                "treatment stops at the corner"
            );
            assert_eq!(face_loops(mesh, 6.), 2);
        }
        let interrupted = format!(
            "{source}const notch = box({{ at: [13,6,-1], size: [2,3,8] }});\nconst altered = subtract(drilled, notch);\n{}",
            treatment.replace("(drilled,", "(altered,")
        );
        let output = crate::render_model(&interrupted, None).result.unwrap();
        assert!(
            output.step_issues["finished"]
                .message
                .contains("no longer matches")
        );
    }
}

#[test]
fn circular_hole_treatments_follow_a_cylinder_cutter() {
    let source = r#"// scadence-model:1
const blank = box({ at: [0,0,0], size: [40,30,6] });
const cutter = cylinder({ at: [12,12,-1], radius: 4, height: 8 });
const drilled = subtract(blank, cutter);
"#;
    for (kind, property) in [("chamfer", "distance"), ("fillet", "radius")] {
        let treatment = format!(
            "const finished = {kind}(drilled, {{ rim: {{ cut: drilled, index: [0,0] }}, {property}: 1 }});\n"
        );
        for (x, r) in [(12., 4.), (19., 5.)] {
            let code = format!("{source}{treatment}").replace(
                "[12,12,-1], radius: 4",
                &format!("[{x},12,-1], radius: {r}"),
            );
            let output = crate::render_model(&code, None).result.unwrap();
            assert!(
                output.diagnostics.is_empty() && output.step_issues.is_empty(),
                "{:?}",
                output.step_issues
            );
            let mesh = &output
                .bodies
                .iter()
                .find(|(id, _)| id == "blank")
                .unwrap()
                .1;
            assert!(
                !cap_hits(mesh, [x + r + 0.5, 12.], 6.) && cap_hits(mesh, [x + r + 0.5, 12.], 0.)
            );
            assert_eq!(face_loops(mesh, 6.), 2);
        }
        let interrupted = format!(
            "{source}const notch = box({{ at: [15,11,-1], size: [3,2,8] }});\nconst altered = subtract(drilled, notch);\n{}",
            treatment.replace("(drilled,", "(altered,")
        );
        let output = crate::render_model(&interrupted, None).result.unwrap();
        assert!(
            output.step_issues["finished"]
                .message
                .contains("no longer matches")
        );
    }
}

#[test]
fn one_treatment_bevels_all_50_pegboard_openings() {
    let (source, view) = include_str!("../../../../examples/pegboard-ui.scadence")
        .split_once("view(")
        .unwrap();
    let rims: Vec<_> = ["result_1", "result_2"]
        .into_iter()
        .flat_map(|cut| {
            (0..5).flat_map(move |x| {
                (0..5).map(move |y| format!("{{ cut: {cut}, index: [{x},{y}] }}"))
            })
        })
        .collect();
    let code = format!(
        "{source}const batch = chamfer(result_2, {{ rims: [{}], distance: 0.6 }});\nview({view}",
        rims.join(",")
    );
    let output = crate::render_model(&code, None).result.unwrap();
    assert!(
        output.diagnostics.is_empty() && output.step_issues.is_empty(),
        "{:?}",
        output.step_issues
    );
    let mesh = &output
        .bodies
        .iter()
        .find(|(id, _)| id == "body_1")
        .unwrap()
        .1;
    assert_eq!(face_loops(mesh, 4.), 51);
    for row in 0..10 {
        for col in 0..5 {
            let p = [
                -90. + 40. * col as f32 + 20. * (row % 2) as f32 + 2.8,
                -90. + 20. * row as f32,
            ];
            assert!(!cap_hits(mesh, p, 4.) && cap_hits(mesh, p, 0.));
        }
    }
}

#[test]
fn movie_pegboard_sketch_preview_updates_lines_without_building_solids() {
    let source = include_str!("../../../../examples/pegboard-movie.scadence").replace(
        "at: [-70, -70], width: 5, length: 15, angle: 90 })",
        "at: [-70, -70], width: 5, length: 15, angle: 90 }), line_1: line({ from: [-80, -70], to: [-60, -70] })",
    );
    let rendered = crate::render_model_sketches(&source, None).result.unwrap();
    let sketch = rendered
        .outline
        .iter()
        .find(|s| s.id == "sketch_3")
        .unwrap();
    assert_eq!(
        sketch.open_lines,
        [vec![[-80., -70., 0.], [-60., -70., 0.]]]
    );
    assert!(
        sketch
            .topology
            .as_ref()
            .unwrap()
            .sketch_line("line_1")
            .is_some()
    );
    assert!(rendered.mesh.is_empty() && rendered.bodies.is_empty());
    assert!(rendered.treatment_views.is_empty());
}

#[test]
fn movie_pegboard_keeps_all_fifty_rim_references_with_extra_sketch_drawings() {
    let source = include_str!("../../../../examples/pegboard-movie.scadence").replace(
        "at: [-90, -90], width: 5, length: 15, angle: 90 })",
        "at: [-90, -90], width: 5, length: 15, angle: 90 }), extra: rectangle({ at: [-105, -100], size: [30, 10] })",
    );
    let rendered = crate::render_model_with_history(&source, None)
        .result
        .unwrap();
    assert!(
        rendered.step_issues.is_empty(),
        "{:?}",
        rendered.step_issues
    );
    let plate = &rendered
        .bodies
        .iter()
        .find(|(id, _)| id == "body_1")
        .unwrap()
        .1;
    assert_eq!(face_loops(plate, 4.), 51);
    // The slot lip remains rounded even where the extra rectangle crosses its sketch.
    let lip = [-87.2, -90.];
    assert!(!cap_hits(plate, lip, 4.) && cap_hits(plate, lip, 0.));
}

#[test]
fn movie_pegboard_keeps_all_fifty_through_openings() {
    let source = include_str!("../../../../examples/pegboard-movie.scadence");
    let mut replay = crate::replay::Replay::new(source.into(), None).unwrap();
    let mut finished = None;
    while let Some(step) = replay.advance() {
        finished = Some(step.unwrap());
    }
    let finished = finished.unwrap();
    let plate = &finished
        .bodies
        .iter()
        .find(|(id, _)| id == "body_1")
        .unwrap()
        .1;
    assert_eq!(face_loops(plate, 4.), 51);
    let reference = crate::render_model(
        include_str!("../../../../examples/pegboard-finished.scadence"),
        None,
    )
    .result
    .unwrap();
    assert!(reference.step_issues.is_empty());
    let reference = &reference
        .bodies
        .iter()
        .find(|(id, _)| id == "body_1")
        .unwrap()
        .1;
    assert_eq!(crate::mesh_bounds(plate), crate::mesh_bounds(reference));
    let delta = (crate::mesh_volume(plate) - crate::mesh_volume(reference)).abs();
    // Different construction histories may triangulate the corner arcs differently.
    assert!(
        delta < 4.,
        "finished pegboard volume difference: {delta} mm³"
    );
    for row in 0..10 {
        for column in 0..5 {
            let center = [
                -90. + 40. * column as f32 + 20. * (row % 2) as f32,
                -90. + 20. * row as f32,
            ];
            assert!(
                !vertical_ray_hits(plate, center),
                "Closed opening at {center:?}"
            );
            let lip = [center[0] + 2.8, center[1]];
            assert!(
                !cap_hits(plate, lip, 4.) && cap_hits(plate, lip, 0.),
                "Missing top slot chamfer at {center:?}"
            );
        }
    }
}

#[test]
fn one_step_treats_two_separate_hole_lips() {
    let source = r#"// scadence-model:1
const blank = box({ at: [0,0,0], size: [40,30,6] });
const cutter = box({ at: [10,8,-1], size: [8,6,8] });
const drilled = subtract(blank, cutter);
const finished = fillet(drilled, { seams: [["top", { cut: drilled, face: "front" }], ["top", { cut: drilled, face: "back" }]], radius: 1 });
"#;
    let out = crate::render_model(source, None).result.unwrap();
    assert!(out.diagnostics.is_empty() && out.step_issues.is_empty());
    let mesh = &out.bodies.iter().find(|(id, _)| id == "blank").unwrap().1;
    for y in [7.5, 14.5] {
        assert!(!cap_hits(mesh, [14., y], 6.) && cap_hits(mesh, [14., y], 0.));
    }
    assert!(cap_hits(mesh, [9.5, 11.], 6.));
}

fn cap_hits(mesh: &Mesh, [x, y]: [f32; 2], z: f32) -> bool {
    mesh.indices.as_chunks::<3>().0.iter().any(|ids| {
        let p = ids.map(|i| mesh.positions[i as usize]);
        if p.iter().any(|q| q[2] != z) {
            return false;
        }
        let signs = [0, 1, 2].map(|i| {
            let [a, b, _] = p[i];
            let [c, d, _] = p[(i + 1) % 3];
            (c - a) * (y - b) - (d - b) * (x - a)
        });
        signs.iter().all(|cross| *cross >= 0.) || signs.iter().all(|cross| *cross <= 0.)
    })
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
